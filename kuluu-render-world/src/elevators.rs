#![cfg(not(target_arch = "wasm32"))]

//! Lift platforms. The server only says which leg a lift is on, on the
//! platform entity's animation byte, and when it began, in the 0x0E name block;
//! it never moves the platform or anyone standing on it. The platform's `@`
//! FourCC is at once its MZB placement group, the zone-DAT directory holding
//! its `mv01` / `mv10` routines and the tag of the RID box that states its two
//! floor heights.
//!
//! The reference binds a platform entity to the shaft its server label names
//! and moves the deck to the upper floor on animation 11 and to the lower floor
//! on 10, the opposite of the names LandSandBoat gives the two bytes
//! (`docs/lift-observations.md`). Binding by position instead, with the bytes
//! read by their names, inverts twice and happens to match Metalworks, whose
//! labels name the other shaft; it fails for a single shaft such as
//! Palborough Mines.

use bevy::prelude::*;
use bevy::tasks::futures_lite::future;
use bevy::tasks::AsyncComputeTaskPool;

use ffxi_vocab::transport::MODEL_ELEVATOR;
use kuluu_snapshot::EntityLook;

use crate::zone_doors::ZoneDoors;
use kuluu_render_actors::scene::TrackedEntities;
use kuluu_render_core::snapshot::{effective_zone_file_id, SceneState};
use kuluu_render_core::vana_time::{VanaClock, EARTH_EPOCH_UNIX};
use kuluu_render_effects::scheduler_runtime::{enqueue_routine, ActionAssets, ActiveScheduler};
pub use kuluu_render_gfx::zone_lifts::{
    load_shafts, platform_height, routine_for, shafts, LiftLegs, LiftRider, Shaft, ShaftDir,
    ZoneElevators, RIDE_CAPTURE_YALMS,
};

pub fn sync_zone_elevators(
    scene_state: Res<SceneState>,
    mut lifts: ResMut<ZoneElevators>,
    dat_root: Res<kuluu_render_core::dat_root::SharedDatRoot>,
) {
    let Some(root) = dat_root.get() else {
        return;
    };
    let current = effective_zone_file_id(&scene_state.snapshot);
    if current != lifts.source_file_id {
        lifts.source_file_id = current;
        lifts.clear_zone_state();
        if let Some(file_id) = current {
            let root = root.clone();
            lifts.load =
                Some(AsyncComputeTaskPool::get().spawn(async move { load_shafts(&root, file_id) }));
        }
    }
    let Some(task) = &mut lifts.load else { return };
    let Some(data) = future::block_on(future::poll_once(task)) else {
        return;
    };
    info!(
        "elevators: DAT {:?} -> {} lift shaft(s)",
        lifts.source_file_id,
        data.len()
    );
    lifts.shafts = data;
    lifts.load = None;
}

/// A lift platform entity, tagged once its FourCC matched a shaft.
#[derive(Component, Debug, Clone, Copy)]
pub struct ElevatorNpc {
    pub four_cc: u32,
    /// Last animation byte acted on; the server repeats it on every 0x0E.
    pub animation: u8,
}

fn shaft_label(four_cc: u32) -> String {
    String::from_utf8_lossy(&four_cc.to_le_bytes()).into_owned()
}

/// Poses every platform from the wire's leg + timestamp ([`LiftLegs::height`]),
/// and starts the leg's routine (its sounds and effects) when the byte changes.
/// A platform first seen mid-leg takes its computed height silently, as a door
/// first seen open takes its pose.
pub fn drive_elevators(
    scene_state: Res<SceneState>,
    tracked: Res<TrackedEntities>,
    clock: Res<VanaClock>,
    mut lifts: ResMut<ZoneElevators>,
    mut doors: ResMut<ZoneDoors>,
    mut q_npc: Query<&mut ElevatorNpc>,
    mut commands: Commands,
) {
    if lifts.shafts.is_empty() {
        return;
    }
    let now = clock.earth_unix_now() - EARTH_EPOCH_UNIX as f64;
    let lifts = &mut *lifts;
    for wire in &scene_state.snapshot.entities {
        let Some(EntityLook::Transport {
            size: MODEL_ELEVATOR,
            model_id,
            animation_start,
            travel_secs,
        }) = wire.look
        else {
            continue;
        };
        let Some(four_cc) = lifts.shaft_for([wire.pos.x, wire.pos.y, wire.pos.z], model_id) else {
            continue;
        };
        let Some(shaft) = lifts.shafts.get(&four_cc) else {
            continue;
        };
        let Some(routine) = routine_for(wire.animation) else {
            continue;
        };
        let travel = shaft.dir.leg_secs(&routine, travel_secs);
        let Some(height) = lifts.legs.height(
            four_cc,
            &shaft.rect,
            wire.animation,
            animation_start,
            travel,
            now,
        ) else {
            continue;
        };
        lifts.heights.insert(four_cc, height);
        if let Some(rest) = platform_height(&shaft.rect, wire.animation, None, None) {
            lifts.destinations.insert(four_cc, rest);
        }
        doors.set_platform_height(four_cc, height);

        let Some(&entity) = tracked.by_id.get(&wire.id) else {
            continue;
        };
        let changed = match q_npc.get_mut(entity) {
            Ok(mut npc) => {
                if npc.animation == wire.animation {
                    continue;
                }
                npc.animation = wire.animation;
                true
            }
            Err(_) => {
                commands.entity(entity).try_insert(ElevatorNpc {
                    four_cc,
                    animation: wire.animation,
                });
                false
            }
        };
        if !changed {
            continue;
        }
        let Some(active) = ActiveScheduler::from_main(&shaft.dir.routines, &routine) else {
            continue;
        };
        enqueue_routine(&mut commands, entity, active.with_target(Some(entity)));
        commands.entity(entity).try_insert_if_new(ActionAssets {
            seps: shaft.dir.seps.clone(),
            generators: shaft.dir.generators.clone(),
            ..Default::default()
        });
        info!(
            "elevators: {} runs {} over {:?}s",
            shaft_label(four_cc),
            String::from_utf8_lossy(&routine),
            travel
        );
    }
}

pub struct ElevatorsPlugin;

/// The deck poses are published before the frame's movement ticks. The rider, the deck's
/// collision, the other actors and the drawn deck then read one height in each frame.
impl Plugin for ElevatorsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ZoneElevators>().add_systems(
            RunFixedMainLoop,
            (sync_zone_elevators, drive_elevators)
                .chain()
                .in_set(RunFixedMainLoopSystems::BeforeFixedMainLoop),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffxi_dat::scheduler::{Scheduler, StageKind};
    use ffxi_dat::scheduler::{SchedulerStage, TimedStage};
    use ffxi_dat::zone_interaction::ZoneInteraction;
    use ffxi_proto::decode::animation;
    use kuluu_render_core::frame_clock::ROUTINE_FPS;
    use kuluu_render_gfx::zone_lifts::*;

    const SHAFT: [u8; 4] = *b"@6l0";
    const LOWER_FLOOR_Y: f32 = 1.962;
    const UPPER_FLOOR_Y: f32 = -9.983;
    const TRAVEL_FRAMES: u16 = 480;

    fn shaft_rect() -> ZoneInteraction {
        ZoneInteraction {
            position: [-56.0, -13.1, -12.0],
            rect_class: 0,
            orientation: [0.0; 3],
            size: [5.15, 31.475, 5.15],
            source_id: ffxi_dat::datid::DatId(SHAFT),
            dest_id: None,
            param: 0,
            terrain_flags: 0,
            map_id: 0,
            elevator_bottom_y: LOWER_FLOOR_Y,
            elevator_top_y: UPPER_FLOOR_Y,
        }
    }

    fn travel_stage(duration: u16) -> TimedStage {
        TimedStage {
            frame: 0,
            stage: SchedulerStage {
                clock_window: None,
                hand_off_to: None,
                stage_words: ffxi_dat::scheduler::SYNTHESIZED_STAGE_WORDS,
                kind: StageKind::ElevatorTravel,
                raw_type: 0x1D,
                delay_frames: duration as i16,
                duration_frames: duration as i16,
                id: [0; 4],
                max_loops: 0,
                transition_in: 0,
                transition_out: 0,
                model_transform: None,
                follow_points: None,
                screen_color: None,
                afterimage: None,
                actor_fade: None,
                idle_transition_time: None,
                flinch_duration: None,
                flinch_blend: None,
                knockback: None,
                defend_pose: None,
                model_visibility: None,
                look: None,
                death_motion_file_scope: None,
                spell_effect: None,
                light_multiplier: None,
                random_group: None,
                sound_range: None,
                control_flow: None,
                actor_rotation: None,
                animation_mode: None,
                hand: None,
                turn_toward_step_degrees: None,
                overlay: None,
                local_dir: ffxi_dat::scheduler::NO_LOCAL_DIR,
                motion_clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
                random_gate_bit: None,
                target_height: None,
                routine_call: 0,
            },
        }
    }

    fn shaft_dir() -> ShaftDir {
        ShaftDir {
            routines: vec![
                Scheduler {
                    name: ROUTINE_UP,
                    stages: vec![travel_stage(TRAVEL_FRAMES)],
                },
                Scheduler {
                    name: ROUTINE_DOWN,
                    stages: vec![travel_stage(TRAVEL_FRAMES)],
                },
            ],
            ..Default::default()
        }
    }

    #[test]
    fn elevator_state_contract() {
        let rect = shaft_rect();
        let dir = shaft_dir();
        let travel = dir.travel_secs(&ROUTINE_UP);
        assert_eq!(travel, Some(TRAVEL_FRAMES as f32 / ROUTINE_FPS));
        assert_eq!(dir.travel_secs(b"mv00"), None);

        // Animation 11 runs floor 0 -> floor 1, so the FFXI y decreases; 10 runs back.
        let near = |a: Option<f32>, b: f32| (a.unwrap() - b).abs() < 1e-4;
        let up = |elapsed| platform_height(&rect, LEG_TO_UPPER, Some(elapsed), travel);
        assert!(near(up(0.0), LOWER_FLOOR_Y));
        assert!(near(up(4.0), (LOWER_FLOOR_Y + UPPER_FLOOR_Y) / 2.0));
        assert!(near(up(8.0), UPPER_FLOOR_Y));
        assert!(
            near(up(500.0), UPPER_FLOOR_Y),
            "a finished leg rests at its floor"
        );
        let down = |elapsed| platform_height(&rect, LEG_TO_LOWER, Some(elapsed), travel);
        assert!(near(down(0.0), UPPER_FLOOR_Y));
        assert!(near(down(8.0), LOWER_FLOOR_Y));
        assert!(
            near(
                platform_height(&rect, LEG_TO_UPPER, None, travel),
                UPPER_FLOOR_Y
            ),
            "no timestamp: the platform is where the leg ends"
        );
        assert!(
            near(
                platform_height(&rect, LEG_TO_UPPER, Some(1.0), None),
                UPPER_FLOOR_Y
            ),
            "no travel length: nothing to interpolate over"
        );
        assert_eq!(
            platform_height(&rect, animation::OPEN_DOOR, Some(1.0), travel),
            None
        );
        assert_eq!(
            routine_for(11),
            Some(ROUTINE_UP),
            "11 rests at the upper floor"
        );
        assert_eq!(
            routine_for(10),
            Some(ROUTINE_DOWN),
            "10 rests at the lower floor"
        );
        assert_eq!(routine_for(animation::NONE), None);

        assert_eq!(
            dir.leg_secs(&ROUTINE_UP, Some(7)),
            Some(7.0),
            "the server's seconds win over the DAT's 480 frames"
        );
        assert_eq!(dir.leg_secs(&ROUTINE_UP, None), Some(8.0));
        assert_eq!(dir.leg_secs(&ROUTINE_UP, Some(0)), Some(8.0));

        // Riding: a wire position inside the shaft box within reach of the platform
        // is carried; the landing above an empty shaft is not.
        let four_cc = u32::from_le_bytes(SHAFT);
        let mut lifts = ZoneElevators::default();
        lifts.shafts.insert(four_cc, Shaft { rect, dir });
        assert_eq!(
            lifts.ride_height([-56.0, -12.0, LOWER_FLOOR_Y]),
            None,
            "no height yet"
        );
        lifts.heights.insert(four_cc, LOWER_FLOOR_Y);
        let at = |lifts: &ZoneElevators, x, z_h, y_v| lifts.ride_height([x, z_h, y_v]);
        assert_eq!(
            at(&lifts, -56.0, -12.0, LOWER_FLOOR_Y + 0.5),
            Some(LOWER_FLOOR_Y)
        );
        assert_eq!(
            at(&lifts, -56.0, -12.0, LOWER_FLOOR_Y - RIDE_CAPTURE_YALMS),
            Some(LOWER_FLOOR_Y)
        );
        assert_eq!(
            at(&lifts, -56.0, -12.0, UPPER_FLOOR_Y),
            None,
            "upper landing, platform below"
        );
        assert_eq!(
            at(&lifts, -56.0, 12.0, LOWER_FLOOR_Y),
            None,
            "the other shaft"
        );
        assert_eq!(
            at(&lifts, -50.0, -12.0, LOWER_FLOOR_Y),
            None,
            "outside the box"
        );
        lifts.set_height(four_cc, -4.0);
        assert_eq!(
            at(&lifts, -56.0, -12.0, -3.9),
            Some(-4.0),
            "carried mid-shaft"
        );
        assert_eq!(
            at(&lifts, -56.0, -12.0, LOWER_FLOOR_Y),
            None,
            "left behind at the floor"
        );

        // Binding: the wire FourCC names the shaft; the box holding the entity
        // only decides for an unlabelled entity.
        const OTHER_SHAFT: [u8; 4] = *b"@6l1";
        let other_cc = u32::from_le_bytes(OTHER_SHAFT);
        let mut other = shaft_rect();
        other.position[2] = -other.position[2];
        other.source_id = ffxi_dat::datid::DatId(OTHER_SHAFT);
        lifts.insert_shaft(Shaft {
            rect: other,
            dir: ShaftDir::default(),
        });
        let centre_of =
            |rect: &ZoneInteraction| [rect.position[0], rect.position[2], rect.position[1]];
        assert_eq!(
            lifts.shaft_for(centre_of(&rect), Some(other_cc)),
            Some(other_cc),
            "an entity labelled for the other shaft drives that shaft"
        );
        assert_eq!(
            lifts.shaft_for(centre_of(&rect), None),
            Some(four_cc),
            "no label needed inside a box"
        );
        assert_eq!(
            lifts.shaft_for([0.0, 0.0, 0.0], Some(other_cc)),
            Some(other_cc),
            "the label decides outside every box too"
        );
        assert_eq!(
            lifts.shaft_for([0.0, 0.0, 0.0], Some(u32::from_le_bytes(*b"@zzz"))),
            None,
            "a label naming no shaft binds nothing"
        );
        assert_eq!(
            lifts.shaft_for(centre_of(&rect), Some(u32::from_le_bytes(*b"@zzz"))),
            Some(four_cc),
            "an unknown label falls back to the box"
        );
        assert_eq!(lifts.shaft_for([0.0, 0.0, 0.0], None), None);
    }

    fn carry_fixture() -> ZoneElevators {
        let mut lifts = ZoneElevators::default();
        lifts.insert_shaft(Shaft {
            rect: shaft_rect(),
            dir: shaft_dir(),
        });
        lifts
    }

    /// Wire (x, y, z) inside the shaft box at height `z`.
    fn in_box(z: f32) -> [f32; 3] {
        [-56.0, -12.0, z]
    }

    #[test]
    fn metalworks_rider_follows_the_drawn_deck_down_and_up() {
        // Paired ride 2026-12-15: the reference rider fell with its deck at 1.46 yalm/s,
        // not at a faster rate of its own.
        let mut lifts = carry_fixture();
        let cc = u32::from_le_bytes(SHAFT);
        lifts.set_height(cc, UPPER_FLOOR_Y);
        lifts.set_destination(cc, UPPER_FLOOR_Y);
        let mut rider = LiftRider::default();
        assert_eq!(
            lifts.carry(&mut rider, in_box(UPPER_FLOOR_Y)),
            Some(UPPER_FLOOR_Y)
        );
        lifts.set_destination(cc, LOWER_FLOOR_Y);
        lifts.set_height(cc, -8.0);
        assert_eq!(
            lifts.carry(&mut rider, in_box(UPPER_FLOOR_Y)),
            Some(-8.0),
            "the rider is on the deck, not ahead of it at the leg's end"
        );
        lifts.set_height(cc, LOWER_FLOOR_Y);
        lifts.set_destination(cc, UPPER_FLOOR_Y);
        lifts.set_height(cc, -2.0);
        assert_eq!(lifts.carry(&mut rider, in_box(-8.0)), Some(-2.0));
        assert!(rider.is_riding());
    }

    #[test]
    fn player_far_from_the_deck_is_not_boarded() {
        let mut lifts = carry_fixture();
        lifts.set_height(u32::from_le_bytes(SHAFT), LOWER_FLOOR_Y);
        let mut rider = LiftRider::default();
        assert_eq!(lifts.carry(&mut rider, in_box(UPPER_FLOOR_Y)), None);
        assert!(!rider.is_riding());
        assert!(!lifts.in_shaft(in_box(UPPER_FLOOR_Y)));
        lifts.set_destination(u32::from_le_bytes(SHAFT), UPPER_FLOOR_Y);
        assert!(lifts.in_shaft(in_box(-3.0)));
    }

    const LEG_STAMP: u32 = 700_000_000;
    const LEG_SECS: f32 = 8.0;
    const REFERENCE_HZ: f32 = 30.0;

    /// The floors a leg leaves and reaches.
    fn floors(animation: u8) -> (f32, f32) {
        if animation == LEG_TO_UPPER {
            (LOWER_FLOOR_Y, UPPER_FLOOR_Y)
        } else {
            (UPPER_FLOOR_Y, LOWER_FLOOR_Y)
        }
    }

    /// Deck heights, one per reference frame, of a leg the client watched begin
    /// `late` seconds after the server's stamp, from the other leg at rest.
    fn watched_leg(animation: u8, late: f64) -> Vec<f32> {
        let rect = shaft_rect();
        let mut legs = LiftLegs::default();
        let cc = u32::from_le_bytes(SHAFT);
        let before = if animation == LEG_TO_UPPER {
            LEG_TO_LOWER
        } else {
            LEG_TO_UPPER
        };
        let start = f64::from(LEG_STAMP) + late;
        legs.height(
            cc,
            &rect,
            before,
            Some(LEG_STAMP - 100),
            Some(LEG_SECS),
            start,
        );
        (0..300)
            .map(|frame| {
                let now = start + f64::from(frame) / f64::from(REFERENCE_HZ);
                legs.height(cc, &rect, animation, Some(LEG_STAMP), Some(LEG_SECS), now)
                    .unwrap()
            })
            .collect()
    }

    #[test]
    fn a_watched_leg_leaves_its_floor_in_equal_steps() {
        const LATE: f64 = 0.66;
        for animation in [LEG_TO_UPPER, LEG_TO_LOWER] {
            let (from, to) = floors(animation);
            let heights = watched_leg(animation, LATE);
            assert_eq!(heights[0], from, "no jump on the first drawn height");
            assert!((heights[299] - to).abs() < 1e-4);
            // Less than a whole second had gone, so the whole leg is left.
            let step = (to - from) / (LEG_SECS * REFERENCE_HZ);
            let moving = (LEG_SECS * REFERENCE_HZ) as usize;
            for pair in heights[..moving].windows(2) {
                assert!(
                    (pair[1] - pair[0] - step).abs() < 1e-4,
                    "{animation}: step {} against {step}",
                    pair[1] - pair[0]
                );
            }
        }
    }

    #[test]
    fn a_platform_first_seen_part_way_takes_its_computed_height() {
        let rect = shaft_rect();
        let mut legs = LiftLegs::default();
        let height = legs.height(
            u32::from_le_bytes(SHAFT),
            &rect,
            LEG_TO_UPPER,
            Some(LEG_STAMP),
            Some(LEG_SECS),
            f64::from(LEG_STAMP) + 4.0,
        );
        let middle = (LOWER_FLOOR_Y + UPPER_FLOOR_Y) / 2.0;
        assert!((height.unwrap() - middle).abs() < 1e-4);
    }

    #[test]
    fn a_rider_follows_a_watched_leg_from_its_floor() {
        let cc = u32::from_le_bytes(SHAFT);
        for animation in [LEG_TO_UPPER, LEG_TO_LOWER] {
            let (from, to) = floors(animation);
            let mut lifts = carry_fixture();
            let mut rider = LiftRider::default();
            let mut z = from;
            for deck in watched_leg(animation, 0.66) {
                lifts.set_height(cc, deck);
                lifts.set_destination(cc, to);
                z = lifts.carry(&mut rider, in_box(z)).unwrap();
                assert_eq!(z, deck);
            }
            assert!((z - to).abs() < 1e-4);
        }
    }

    #[test]
    fn leaving_the_shaft_releases_the_rider() {
        let mut lifts = carry_fixture();
        lifts.set_height(u32::from_le_bytes(SHAFT), LOWER_FLOOR_Y);
        let mut rider = LiftRider::default();
        lifts.carry(&mut rider, in_box(LOWER_FLOOR_Y)).unwrap();
        assert_eq!(lifts.carry(&mut rider, [-70.0, -12.0, LOWER_FLOOR_Y]), None);
        assert!(!rider.is_riding());
    }

    #[test]
    fn remote_actor_in_the_box_is_drawn_on_the_deck_at_any_height() {
        let mut lifts = carry_fixture();
        let cc = u32::from_le_bytes(SHAFT);
        lifts.set_height(cc, LOWER_FLOOR_Y);
        // Fort Ghelsba: a server height 2.2 under the resting deck draws on it.
        assert_eq!(
            lifts.deck_under(in_box(LOWER_FLOOR_Y + 0.2)),
            Some(LOWER_FLOOR_Y)
        );
        // A server height that lags the moving deck follows the deck.
        lifts.set_height(cc, -4.0);
        assert_eq!(lifts.deck_under(in_box(LOWER_FLOOR_Y)), Some(-4.0));
        lifts.set_height(cc, UPPER_FLOOR_Y);
        assert_eq!(lifts.deck_under(in_box(LOWER_FLOOR_Y)), Some(UPPER_FLOOR_Y));
    }

    #[test]
    fn placement_waits_for_the_deck_height_only_inside_a_box() {
        let mut lifts = carry_fixture();
        let here = in_box(LOWER_FLOOR_Y);
        assert!(lifts.deck_pending(here, None), "platform not posed yet");
        assert!(!lifts.deck_pending([-70.0, -12.0, LOWER_FLOOR_Y], None));
        lifts.set_height(u32::from_le_bytes(SHAFT), LOWER_FLOOR_Y);
        assert!(!lifts.deck_pending(here, None), "deck known");
        assert!(
            !lifts.deck_pending(here, Some(7)),
            "no shafts loaded for this zone"
        );
    }

    #[test]
    fn remote_actor_outside_the_box_keeps_its_ground() {
        let mut lifts = carry_fixture();
        lifts.set_height(u32::from_le_bytes(SHAFT), UPPER_FLOOR_Y);
        assert_eq!(lifts.deck_under([-70.0, -12.0, UPPER_FLOOR_Y]), None);
        let empty = ZoneElevators::default();
        assert_eq!(empty.deck_under(in_box(UPPER_FLOOR_Y)), None);
    }

    #[test]
    fn a_shaft_needs_both_its_rect_and_its_routines() {
        assert!(shafts(&[]).is_empty());
        assert!(ZoneElevators::from_dat(&[])
            .shaft(u32::from_le_bytes(SHAFT))
            .is_none());
    }

    #[test]
    fn installed_metalworks_lifts_join_rect_to_routines() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        const METALWORKS_ZONE_DAT: u32 = 337;
        let lifts = ZoneElevators {
            shafts: load_shafts(&root, METALWORKS_ZONE_DAT),
            ..Default::default()
        };
        for tag in [b"@6l0", b"@6l1"] {
            let shaft = lifts.shaft(u32::from_le_bytes(*tag)).expect("lift shaft");
            assert_eq!(shaft.dir.travel_secs(&ROUTINE_UP), Some(8.0));
            assert_eq!(shaft.dir.travel_secs(&ROUTINE_DOWN), Some(8.0));
            assert!(shaft.rect.elevator_top_y < shaft.rect.elevator_bottom_y);
        }
        // The reference's two Metalworks platforms (docs/lift-observations.md):
        // each stands in the box the DAT gives the other label and drives the
        // shaft its label names.
        let labelled_6l0 = [-56.01, 12.01, -13.1];
        let labelled_6l1 = [-55.98, -12.02, -13.1];
        let shaft_6l0 = u32::from_le_bytes(*b"@6l0");
        let shaft_6l1 = u32::from_le_bytes(*b"@6l1");
        assert_eq!(
            lifts.shaft_for(labelled_6l0, Some(shaft_6l0)),
            Some(shaft_6l0)
        );
        assert_eq!(
            lifts.shaft_for(labelled_6l1, Some(shaft_6l1)),
            Some(shaft_6l1)
        );
        // Observed at rest: label @6l0 sends 11 and its deck is up; label @6l1
        // sends 10 and its deck is down.
        let rest = |cc, byte| {
            let rect = &lifts.shaft(cc).unwrap().rect;
            platform_height(rect, byte, None, None).unwrap()
        };
        assert_eq!(
            rest(shaft_6l0, 11),
            lifts.shaft(shaft_6l0).unwrap().rect.elevator_top_y
        );
        assert_eq!(
            rest(shaft_6l1, 10),
            lifts.shaft(shaft_6l1).unwrap().rect.elevator_bottom_y
        );
    }

    /// A box with a lift tag other than the Metalworks one.
    fn tagged_fixture(tag: [u8; 4]) -> (ZoneElevators, u32) {
        let mut rect = shaft_rect();
        rect.source_id = ffxi_dat::datid::DatId(tag);
        rect.position[1] = -20.0;
        rect.size[1] = 80.0;
        let mut lifts = ZoneElevators::default();
        lifts.insert_shaft(Shaft {
            rect,
            dir: ShaftDir::default(),
        });
        (lifts, u32::from_le_bytes(tag))
    }

    /// Reference frames a leg of `travel` seconds takes to its end floor when the client
    /// sees it `late` seconds after its stamp.
    fn leg_frames(rect: &ZoneInteraction, animation: u8, travel: f32, late: f64) -> i32 {
        let mut legs = LiftLegs::default();
        let cc = rect.rect_id();
        let before = if animation == LEG_TO_UPPER {
            LEG_TO_LOWER
        } else {
            LEG_TO_UPPER
        };
        let seen = f64::from(LEG_STAMP) + late;
        legs.height(cc, rect, before, Some(LEG_STAMP - 100), Some(travel), seen);
        let end = platform_height(rect, animation, None, None).unwrap();
        (0..1000)
            .find(|&frame| {
                let now = seen + f64::from(frame) / f64::from(REFERENCE_HZ);
                let height = legs
                    .height(cc, rect, animation, Some(LEG_STAMP), Some(travel), now)
                    .unwrap();
                (height - end).abs() < 1e-3
            })
            .unwrap()
    }

    #[test]
    fn a_leg_lasts_the_server_time_less_the_whole_seconds_gone() {
        // Reference rides: 180 frames at Fort Ghelsba (7 s stated, 24.18 yalms, 0.1343 a
        // frame), 240 or 210 at Metalworks (8 s stated).
        let mut fort = shaft_rect();
        fort.source_id = ffxi_dat::datid::DatId(*b"@3x0");
        (fort.elevator_bottom_y, fort.elevator_top_y) = (-28.0067, -52.1864);
        for animation in [LEG_TO_UPPER, LEG_TO_LOWER] {
            assert_eq!(leg_frames(&fort, animation, 7.0, 1.2), 180);
            assert_eq!(leg_frames(&shaft_rect(), animation, 8.0, 0.9), 240);
            assert_eq!(leg_frames(&shaft_rect(), animation, 8.0, 1.0), 210);
        }
    }

    #[test]
    fn a_leg_stamped_in_the_future_holds_the_deck() {
        let rect = shaft_rect();
        let cc = u32::from_le_bytes(SHAFT);
        let mut legs = LiftLegs::default();
        let mut at = |animation, start, now| {
            legs.height(cc, &rect, animation, Some(start), Some(LEG_SECS), now)
                .unwrap()
        };
        let stamp = f64::from(LEG_STAMP);
        assert_eq!(
            at(LEG_TO_LOWER, LEG_STAMP - 100, stamp - 0.5),
            LOWER_FLOOR_Y
        );
        assert_eq!(at(LEG_TO_UPPER, LEG_STAMP, stamp - 0.5), LOWER_FLOOR_Y);
        assert_eq!(at(LEG_TO_UPPER, LEG_STAMP, stamp), LOWER_FLOOR_Y);
        assert!(at(LEG_TO_UPPER, LEG_STAMP, stamp + 1.0) < LOWER_FLOOR_Y);
    }

    #[test]
    fn rider_and_other_actor_share_the_deck_height_at_fort_ghelsba() {
        let (mut lifts, cc) = tagged_fixture(*b"@3x0");
        let mut rider = LiftRider::default();
        lifts.set_height(cc, UPPER_FLOOR_Y);
        lifts.carry(&mut rider, in_box(UPPER_FLOOR_Y)).unwrap();
        lifts.set_destination(cc, LOWER_FLOOR_Y);
        let mut z = UPPER_FLOOR_Y;
        for deck in [-9.0, -6.0, -1.0, LOWER_FLOOR_Y] {
            lifts.set_height(cc, deck);
            z = lifts.carry(&mut rider, in_box(z)).unwrap();
            assert_eq!(z, deck);
            assert_eq!(lifts.deck_under(in_box(UPPER_FLOOR_Y)), Some(deck));
        }
    }

    #[test]
    fn a_zone_change_drops_every_deck() {
        let mut lifts = carry_fixture();
        lifts.set_height(u32::from_le_bytes(SHAFT), -4.0);
        let mut rider = LiftRider::default();
        lifts.carry(&mut rider, in_box(-4.0)).unwrap();
        lifts.clear_zone_state();
        assert_eq!(lifts.carry(&mut rider, in_box(-4.0)), None);
        assert!(!rider.is_riding());
    }

    #[test]
    fn unmeasured_lift_rider_keeps_pace_with_the_drawn_deck() {
        // Palborough Mines: the reference rider rode in 7.1 to 8.1 s, the deck's 8 s.
        let (mut lifts, cc) = tagged_fixture(*b"@3z0");
        let mut rider = LiftRider::default();
        lifts.set_height(cc, LOWER_FLOOR_Y);
        lifts.carry(&mut rider, in_box(LOWER_FLOOR_Y)).unwrap();
        lifts.set_destination(cc, UPPER_FLOOR_Y);
        lifts.set_height(cc, -4.0);
        assert_eq!(lifts.carry(&mut rider, in_box(LOWER_FLOOR_Y)), Some(-4.0));
    }
}
