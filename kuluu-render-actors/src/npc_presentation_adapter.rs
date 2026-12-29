use std::collections::{HashMap, HashSet};

use bevy::app::PluginGroupBuilder;
use bevy::prelude::*;
use kuluu_snapshot::speed::SPEED_TO_YPS;
use kuluu_snapshot::Stage;

use crate::combat_stance::{
    ground_remote_movers_system, predict_entities_system, track_entity_motion_system, EntityMotion,
    EntityPrediction, PredictSample, NPC_ARRIVAL_WARP_YALMS,
};
use crate::cutscene_actor_state::CutsceneActorState;
use crate::ffxi_actor_render::{tick_live_ffxi_actors, FfxiRenderRoot};
use crate::npc_arrival_timing::{NpcArrivalTiming, NpcArrivalTimingPlugin, NpcArrivalTrajectories};
use crate::npc_presentation_motion::{
    filter_fraction, ActorMotionIdentity, GaitSpeedRule, NpcMotionInput,
    NpcPresentationMotionPlugin, NpcPresentationMotionSet,
};
use crate::target_point_hold::{HeldAtTarget, TargetPointHoldPlugin};
use kuluu_render_core::components::{ActorVisualPosition, WorldEntity};
use kuluu_render_core::entity_table::EntityTable;
use kuluu_render_core::snapshot::SceneState;

pub struct RemoteNpcMotionPlugins;

impl PluginGroup for RemoteNpcMotionPlugins {
    fn build(self) -> PluginGroupBuilder {
        PluginGroupBuilder::start::<Self>()
            .add(NpcArrivalTimingPlugin)
            .add(NpcPresentationMotionPlugin)
            .add(NpcPresentationAdapterPlugin)
            .add(TargetPointHoldPlugin)
    }
}

/// Samples the observed thirty gameplay frames per second independently of host rendering.
/// Each sampled frame supplies the two logical ticks observed in that baseline.
///
/// Every unmounted Mob, Pet and NPC gets its walk or run pick from the speed filter
/// (docs/actor-swing-and-gait-rules-implement-b978-w6-20261221.json), and so does every relayed
/// player, mounted or not (docs/remote-pc-gait-observations.json). Each NPC kind with a
/// counter-timed arrival is also drawn at the filtered point, behind its arrival point while it
/// moves (docs/npc-arrival-placement-implement-b978-w30-20261222.json). The pose clock moves to
/// the filter only for the branch that [`NpcArrivalTiming::paces_pose`] selects.
pub struct NpcPresentationAdapterPlugin;

#[derive(Resource, Default)]
struct FrameFeed {
    generation: Option<u64>,
    clock_units: u128,
    actors: HashMap<u32, FedActor>,
}

struct FedActor {
    identity: ActorMotionIdentity,
    /// The filtered point places the model.
    drawn: bool,
    /// The filter's gameplay frames drive the pose; otherwise only the gait is published.
    paced: bool,
    host_position: Vec3,
}

impl Plugin for NpcPresentationAdapterPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<FrameFeed>()
            .init_resource::<EntityTable>()
            .configure_sets(
                Update,
                (
                    NpcPresentationMotionSet::Collect,
                    NpcPresentationMotionSet::Publish,
                    NpcPresentationMotionSet::Apply,
                )
                    .chain()
                    .after(predict_entities_system)
                    .after(ground_remote_movers_system)
                    .after(crate::cutscene_actor_state::release_cutscene_actors)
                    .before(track_entity_motion_system)
                    .before(tick_live_ffxi_actors)
                    .before(kuluu_render_core::schedule_sets::ActorPresentationSet::Camera)
                    .before(kuluu_render_core::schedule_sets::ActorPresentationSet::Attachments),
            )
            .add_systems(
                Update,
                collect_frames.in_set(NpcPresentationMotionSet::Collect),
            )
            .add_systems(
                Update,
                apply_placement.in_set(NpcPresentationMotionSet::Apply),
            );
    }
}

fn collect_frames(
    time: Res<Time>,
    scene: Res<SceneState>,
    table: Res<EntityTable>,
    policy: Option<Res<NpcArrivalTiming>>,
    prediction: Res<EntityPrediction>,
    trajectories: Option<Res<NpcArrivalTrajectories>>,
    collision: Option<Res<kuluu_render_gfx::dat_mzb::MzbCollisionGeometry>>,
    cutscene: Res<CutsceneActorState>,
    mut feed: ResMut<FrameFeed>,
    mut inputs: MessageWriter<NpcMotionInput>,
    wires: Query<(
        &WorldEntity,
        &Transform,
        Option<&FfxiRenderRoot>,
        Option<&crate::rotation_drives::ActorRotationDrives>,
        Option<&crate::rotation_drives::PendingTurn>,
    )>,
    roots: Query<
        Option<&crate::ffxi_actor_render::FfxiRenderActor>,
        (With<Transform>, Without<WorldEntity>),
    >,
) {
    let generation = scene.snapshot.zone_generation;
    let window = kuluu_render_gfx::dat_mzb::RemoteGroundWindow::for_zone(scene.snapshot.zone_id);
    if scene.snapshot.stage != Stage::InZone {
        if feed.generation.take().is_some() {
            inputs.write(NpcMotionInput::Reset {
                zone_generation: generation,
            });
        }
        feed.actors.clear();
        feed.clock_units = 0;
        return;
    }
    if feed.generation != Some(generation) {
        inputs.write(NpcMotionInput::Reset {
            zone_generation: generation,
        });
        feed.generation = Some(generation);
        feed.clock_units = 0;
        feed.actors.clear();
    }
    let previous_clock_units = feed.clock_units;
    feed.clock_units += time.delta().as_nanos() * 30;
    let frames = (feed.clock_units / 1_000_000_000) as usize;
    feed.clock_units %= 1_000_000_000;
    let mut live = HashSet::new();
    for (world, transform, root, rotation, turn) in &wires {
        let relayed = world.kind == kuluu_snapshot::EntityKind::Pc;
        if !relayed
            && !matches!(
                world.kind,
                kuluu_snapshot::EntityKind::Npc
                    | kuluu_snapshot::EntityKind::Mob
                    | kuluu_snapshot::EntityKind::Pet
            )
        {
            continue;
        }
        let Some(record) = table.get(world.id) else {
            continue;
        };
        let entity = &record.entity;
        if Some(world.id) == scene.snapshot.self_char_id
            || entity.speed_base == 0
            || (!relayed && entity.mount.is_some())
            || cutscene.is_touched(world.id)
        {
            continue;
        }
        let render_actor = match root {
            Some(root) => match roots.get(root.0) {
                Ok(render_actor) => render_actor,
                Err(_) => continue,
            },
            None => None,
        };
        // A relayed player's filter follows the report position, not the drawn point, which has
        // already closed on it once. The filter reads ground travel only, so a report that only
        // changes height gives no gait
        // (docs/play-sequence-animation-paired-implement-084c-w746-20261226.json).
        let host_position = if relayed {
            let Some(report) = prediction
                .by_id
                .get(&world.id)
                .and_then(PredictSample::relayed_report)
            else {
                continue;
            };
            report.with_y(0.0)
        } else {
            transform.translation
        };
        let drawn = policy.as_ref().is_some_and(|policy| policy.handles(entity))
            && prediction
                .by_id
                .get(&world.id)
                .is_some_and(|sample| sample.has_authored_npc_timing());
        // Without a body only a paced actor gathers a gait, for its body to start from.
        if root.is_none() && !drawn {
            continue;
        }
        let paced = drawn
            && root.is_some()
            && policy
                .as_ref()
                .is_some_and(|policy| policy.paces_pose(entity))
            && entity.animation == ffxi_proto::decode::animation::NONE
            && entity.bt_target_id == 0
            && rotation.is_none()
            && turn.is_none()
            && render_actor.is_none_or(|actor| actor.prepared_motions().is_none());
        let actor = ActorMotionIdentity {
            world_id: world.id,
            incarnation: root.map_or(UNBUILT_INCARNATION, |root| root.0.to_bits()),
        };
        live.insert(world.id);
        let previous = feed.actors.insert(
            world.id,
            FedActor {
                identity: actor,
                drawn,
                paced,
                host_position,
            },
        );
        let adopted = previous.as_ref().is_some_and(|previous| {
            previous.identity.incarnation == UNBUILT_INCARNATION
                && actor.incarnation != UNBUILT_INCARNATION
        });
        let fresh = previous
            .as_ref()
            .is_none_or(|previous| previous.identity != actor && !adopted);
        if let Some(previous) = previous.as_ref() {
            if adopted {
                inputs.write(NpcMotionInput::Adopt {
                    from: previous.identity,
                    to: actor,
                });
            } else if fresh {
                inputs.write(NpcMotionInput::Remove {
                    actor: previous.identity,
                });
            } else if previous.paced && !paced {
                inputs.write(NpcMotionInput::ReleasePose { actor });
            }
        }
        let deadline = |frame: usize| {
            (((frame + 1) as u128 * 1_000_000_000 - previous_clock_units) as f64 / 30_000_000_000.0)
                as f32
        };
        let animation_base_speed = gait_base_speed(entity, relayed);
        let speed_rule = gait_speed_rule(entity, relayed);
        if !paced {
            let from = previous
                .filter(|_| !fresh)
                .map(|previous| previous.host_position)
                .filter(|from| from.distance(host_position) <= NPC_ARRIVAL_WARP_YALMS)
                .unwrap_or(host_position);
            for frame in 0..frames.max(usize::from(fresh)) {
                let fraction = (deadline(frame) / time.delta_secs().max(1e-4)).clamp(0.0, 1.0);
                inputs.write(NpcMotionInput::Gait {
                    zone_generation: generation,
                    actor,
                    arrival_position: from.lerp(host_position, fraction),
                    game_ticks: 2.0,
                    animation_base_speed,
                    speed_rule,
                });
            }
            continue;
        }
        let heading = prediction.by_id[&world.id].rendered_heading_rad;
        let trajectory = trajectories
            .as_ref()
            .and_then(|cache| cache.by_id.get(&world.id));
        let sample_position = |seconds| {
            let trajectory = trajectory?;
            let mut position = trajectory.sample.preview_npc_position(seconds)?;
            if let Some(reference) = trajectory.ground_reference {
                if let Some(height) = collision
                    .as_ref()
                    .and_then(|geometry| geometry.ground_remote(position.xz(), reference, window))
                {
                    position.y = height;
                }
            }
            Some(position)
        };
        // External transform owners and manual providers retain their existing endpoint contract.
        let uses_trajectory = sample_position(time.delta_secs().max(1e-4))
            .is_some_and(|endpoint| endpoint.distance(transform.translation) < 0.0001);
        for frame in 0..frames.max(usize::from(fresh)) {
            let arrival_position = if uses_trajectory && frames > 0 {
                sample_position(deadline(frame)).unwrap_or(transform.translation)
            } else {
                transform.translation
            };
            inputs.write(NpcMotionInput::Frame {
                zone_generation: generation,
                actor,
                arrival_position,
                game_ticks: 2.0,
                animation_base_speed,
                speed_rule,
                heading_radians: heading,
            });
        }
    }
    feed.actors.retain(|id, fed| {
        if live.contains(id) {
            true
        } else {
            inputs.write(NpcMotionInput::Remove {
                actor: fed.identity,
            });
            false
        }
    });
}

/// The placement written for one wire entity.
struct OwnedPlacement {
    root: Entity,
    /// Drawn point minus the entity origin.
    lag: Vec3,
    /// A target point hold placed the model, so the model returns at once when the hold ends.
    held: bool,
}

/// A lag below this is dropped once no filter owns the actor.
const RELEASED_LAG_YALMS: f32 = 0.01;

/// The incarnation of an actor that has no body. No entity has these bits.
const UNBUILT_INCARNATION: u64 = 0;

/// The server does not raise the speed bytes of a mounted player; the reference paces its gait
/// from this share of the base speed.
const MOUNTED_GAIT_BASE_SCALE: f32 = 1.6;

/// The animation base speed, in yalms per second, that the gait filter divides the measured
/// ground speed by. The current speed takes no part for a relayed player on foot or mounted: the
/// reference keeps its walk and run at current speed 0
/// (docs/stage45-reference-readings-implement-d433-w272-20261227.json).
fn gait_base_speed(entity: &kuluu_snapshot::Entity, relayed: bool) -> f32 {
    let scale = if relayed && entity.mount.is_some() {
        MOUNTED_GAIT_BASE_SCALE
    } else {
        1.0
    };
    f32::from(entity.speed_base) * SPEED_TO_YPS * scale
}

/// A relayed player is never stopped by its current speed: the reference keeps its walk and run at
/// current speed 0 (docs/stage45-reference-readings-implement-d433-w272-20261227.json).
fn gait_speed_rule(entity: &kuluu_snapshot::Entity, relayed: bool) -> GaitSpeedRule {
    GaitSpeedRule {
        server_stopped: !relayed && entity.speed == 0,
        monstrosity: entity.monstrosity,
    }
}

/// Draws each actor at its [`HeldAtTarget`] point, else at its filtered point. When another owner
/// takes the actor's origin, for example an event, the lag closes at the filter's rate, so the
/// model does not jump.
fn apply_placement(
    mut commands: Commands,
    time: Res<Time>,
    scene: Res<SceneState>,
    feed: Res<FrameFeed>,
    motion: Res<EntityMotion>,
    mut wires: Query<(
        Entity,
        &WorldEntity,
        &Transform,
        Option<&FfxiRenderRoot>,
        Option<&mut ActorVisualPosition>,
        Option<&HeldAtTarget>,
    )>,
    mut roots: Query<&mut Transform, Without<WorldEntity>>,
    mut owned: Local<HashMap<Entity, OwnedPlacement>>,
) {
    let ticks_past_frame = (feed.clock_units as f64 / 1_000_000_000.0 * 2.0) as f32;
    let in_zone = scene.snapshot.stage == Stage::InZone;
    let mut live = HashMap::new();
    for (wire, world, parent, root, visual, hold) in &mut wires {
        let Some(root) = root else { continue };
        let actor = ActorMotionIdentity {
            world_id: world.id,
            incarnation: root.0.to_bits(),
        };
        let filtered = feed
            .actors
            .get(&world.id)
            .filter(|fed| fed.drawn && fed.identity == actor)
            .and_then(|_| motion.presentations.filtered(actor))
            .map(|presentation| presentation.render_position_after(ticks_past_frame));
        let hold = hold.filter(|_| in_zone).map(|hold| hold.position);
        let position = match hold.or(filtered) {
            Some(position) => position,
            None => {
                let Some(placement) = owned
                    .get(&wire)
                    .filter(|placement| in_zone && !placement.held && placement.root == root.0)
                else {
                    continue;
                };
                let lag = placement.lag * (1.0 - filter_fraction(time.delta_secs() * 60.0));
                if lag.length() < RELEASED_LAG_YALMS {
                    continue;
                }
                parent.translation + lag
            }
        };
        if let Ok(mut transform) = roots.get_mut(root.0) {
            let position = ActorVisualPosition(position);
            transform.translation = position.local_offset(parent);
            if let Some(mut visual) = visual {
                visual.set_if_neq(position);
            } else {
                commands.entity(wire).insert(position);
            }
            live.insert(
                wire,
                OwnedPlacement {
                    root: root.0,
                    lag: position.0 - parent.translation,
                    held: hold.is_some(),
                },
            );
        }
    }
    for (wire, placement) in owned.iter() {
        let kept = live.get(wire).map(|live| live.root);
        if kept != Some(placement.root) {
            if let Ok(mut transform) = roots.get_mut(placement.root) {
                transform.translation = Vec3::ZERO;
            }
        }
        if kept.is_none() {
            if let Ok(mut entity) = commands.get_entity(*wire) {
                entity.remove::<ActorVisualPosition>();
            }
        }
    }
    *owned = live;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::combat_stance::{track_entity_motion_system, MotionProbe, Mover};
    use crate::npc_presentation_motion::LocomotionGait;
    use kuluu_snapshot::{Entity as WireEntity, EntityKind, EntityLook, PositionUpdate};
    use std::time::Duration;

    fn npc() -> WireEntity {
        WireEntity {
            id: 1,
            act_index: 1,
            kind: EntityKind::Npc,
            name: Some("Patrol".into()),
            pos: Default::default(),
            heading: 0,
            hp_pct: Some(100),
            bt_target_id: 0,
            face_target: 0,
            position_update: Some(PositionUpdate {
                counter: 53,
                previous_counter: Some(0),
                revision: 2,
                keeps_server_height: false,
            }),
            claim_id: 0,
            speed: 13,
            speed_base: 50,
            look: Some(EntityLook::Equipped {
                face: 1,
                race: 5,
                head: 0,
                body: 0,
                hands: 0,
                legs: 0,
                feet: 0,
                main: 0,
                sub: 0,
                ranged: 0,
            }),
            animation: 0,
            animationsub: 5,
            mount: None,
            status: 0,
            char_flags: Default::default(),
            monstrosity: false,
            monster_name: None,
            costume: None,
            name_vis: None,
        }
    }

    fn setup(with_provider: bool) -> (App, Entity, Entity) {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<SceneState>()
            .init_resource::<EntityPrediction>()
            .init_resource::<CutsceneActorState>()
            .insert_resource(MotionProbe::init())
            .add_plugins(NpcPresentationMotionPlugin);
        if with_provider {
            app.add_plugins(NpcArrivalTimingPlugin);
        }
        app.add_plugins(NpcPresentationAdapterPlugin)
            .add_systems(Update, track_entity_motion_system);
        {
            let mut state = app.world_mut().resource_mut::<SceneState>();
            state.snapshot.stage = Stage::InZone;
            state.snapshot.zone_generation = 1;
            state.snapshot.entities = vec![npc()];
        }
        app.world_mut().resource_mut::<EntityTable>().upsert(&npc());
        let mut prediction = app.world_mut().resource_mut::<EntityPrediction>();
        prediction.observe_counter_timed_npc(
            1,
            Vec3::ZERO,
            0,
            13,
            50,
            PositionUpdate {
                counter: 0,
                previous_counter: None,
                revision: 1,
                keeps_server_height: false,
            },
        );
        prediction.observe_counter_timed_npc(
            1,
            Vec3::new(0.3, 0.0, 0.0),
            0,
            13,
            50,
            PositionUpdate {
                counter: 53,
                previous_counter: Some(0),
                revision: 2,
                keeps_server_height: false,
            },
        );
        let root = app
            .world_mut()
            .spawn(Transform::from_rotation(Quat::from_rotation_x(0.7)))
            .id();
        let wire = app
            .world_mut()
            .spawn((
                WorldEntity {
                    id: 1,
                    act_index: 1,
                    kind: EntityKind::Npc,
                },
                Transform::from_rotation(Quat::from_rotation_y(0.4)),
                FfxiRenderRoot(root),
            ))
            .id();
        app.world_mut().spawn((
            WorldEntity {
                id: 2,
                act_index: 2,
                kind: EntityKind::Pc,
            },
            Transform::from_xyz(5.0, 0.0, 0.0),
        ));
        app.update();
        (app, wire, root)
    }

    fn step(app: &mut App, wire: Entity, position: f32, seconds: f32) {
        app.world_mut()
            .get_mut::<Transform>(wire)
            .unwrap()
            .translation
            .x = position;
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f32(seconds));
        app.update();
    }

    /// Report frames (30 per second) and x positions that the reference received from one run,
    /// and the last frames after the final report on which it started run and walk
    /// (docs/remote-pc-gait-observations.json).
    struct RecordedRun {
        mounted: bool,
        packet_speed: u8,
        start_x: f32,
        reports: &'static [(usize, f32)],
        last_run_frame: usize,
        last_walk_frame: usize,
    }

    const RECORDED_RUNS: [RecordedRun; 2] = [
        RecordedRun {
            mounted: false,
            packet_speed: 50,
            start_x: -394.5,
            reports: &[
                (49, -398.5415),
                (60, -400.7516),
                (83, -402.6792),
                (96, -404.8553),
                (108, -409.187),
                (119, -411.6939),
                (132, -413.7167),
                (144, -415.8891),
                (156, -417.8512),
                (168, -419.5),
            ],
            last_run_frame: 11,
            last_walk_frame: 16,
        },
        RecordedRun {
            mounted: true,
            packet_speed: 40,
            start_x: -379.5,
            reports: &[
                (22, -381.117),
                (34, -384.3793),
                (45, -387.5706),
                (57, -390.7274),
                (69, -393.9638),
                (81, -397.3739),
                (93, -400.6368),
                (104, -404.0356),
                (116, -407.256),
                (128, -410.4894),
                (139, -413.9152),
                (151, -417.1802),
                (164, -419.5),
            ],
            last_run_frame: 11,
            last_walk_frame: 17,
        },
    ];

    #[test]
    fn a_relayed_player_whose_report_changes_only_height_keeps_the_idle_gait() {
        const ID: u32 = 3;
        const FRAMES: usize = 30;
        const RAISED_AT: usize = 10;
        const RAISE_YALMS: f32 = 0.3;
        const FRAME: Duration = Duration::from_nanos(33_333_334);
        let (mut app, _, _) = setup(false);
        app.add_systems(Update, predict_entities_system);
        let mut player = npc();
        player.id = ID;
        player.act_index = ID as u16;
        player.kind = EntityKind::Pc;
        player.speed = 50;
        player.speed_base = 50;
        app.world_mut()
            .resource_mut::<EntityTable>()
            .upsert(&player);
        let root = app.world_mut().spawn(Transform::default()).id();
        app.world_mut().spawn((
            WorldEntity {
                id: ID,
                act_index: ID as u16,
                kind: EntityKind::Pc,
            },
            Transform::default(),
            FfxiRenderRoot(root),
        ));
        for frame in 0..FRAMES {
            let height = if frame < RAISED_AT { 0.0 } else { RAISE_YALMS };
            app.world_mut()
                .resource_mut::<EntityPrediction>()
                .observe_moved_by(
                    ID,
                    Vec3::new(0.0, height, 0.0),
                    0,
                    50,
                    50,
                    Mover::Client { mounted: false },
                );
            app.world_mut().resource_mut::<Time>().advance_by(FRAME);
            app.update();
            let gait = app
                .world()
                .resource::<EntityMotion>()
                .presentations
                .gait(ActorMotionIdentity {
                    world_id: ID,
                    incarnation: root.to_bits(),
                })
                .map(|presentation| presentation.gait);
            assert_ne!(gait, Some(LocomotionGait::Walk), "frame {frame}");
            assert_ne!(gait, Some(LocomotionGait::Run), "frame {frame}");
        }
    }

    #[test]
    fn a_patrol_that_moves_while_its_body_loads_starts_with_its_gait() {
        for stride in [0.04, 0.0] {
            let (mut app, wire, root) = setup(true);
            app.world_mut().entity_mut(wire).remove::<FfxiRenderRoot>();
            let mut x = 0.0;
            for _ in 0..60 {
                x += stride;
                step(&mut app, wire, x, 1.0 / 30.0);
            }
            app.world_mut()
                .entity_mut(wire)
                .insert(FfxiRenderRoot(root));
            step(&mut app, wire, x, 0.001);
            let speed = app
                .world()
                .resource::<EntityMotion>()
                .presentations
                .gait(ActorMotionIdentity {
                    world_id: 1,
                    incarnation: root.to_bits(),
                })
                .map(|presentation| presentation.normalized_speed)
                .expect("the new body has a gait on its first frame");
            assert_eq!(speed > 0.0, stride > 0.0, "stride {stride}: {speed}");
        }
    }

    /// The gait a watched player shows after moving at `yps` yalms per second.
    fn watched_gait(
        speed: u8,
        yps: f32,
        mount: Option<kuluu_snapshot::Mount>,
    ) -> Option<LocomotionGait> {
        const ID: u32 = 3;
        const FRAME: Duration = Duration::from_nanos(33_333_334);
        let (mut app, _, _) = setup(false);
        app.add_systems(Update, predict_entities_system);
        let mut player = npc();
        player.id = ID;
        player.act_index = ID as u16;
        player.kind = EntityKind::Pc;
        player.speed = speed;
        player.speed_base = 50;
        player.mount = mount;
        app.world_mut()
            .resource_mut::<EntityTable>()
            .upsert(&player);
        let root = app.world_mut().spawn(Transform::default()).id();
        app.world_mut().spawn((
            WorldEntity {
                id: ID,
                act_index: ID as u16,
                kind: EntityKind::Pc,
            },
            Transform::default(),
            FfxiRenderRoot(root),
        ));
        for frame in 0..90 {
            app.world_mut()
                .resource_mut::<EntityPrediction>()
                .observe_moved_by(
                    ID,
                    Vec3::new(frame as f32 * yps / 30.0, 0.0, 0.0),
                    0,
                    speed,
                    50,
                    Mover::Client {
                        mounted: mount.is_some(),
                    },
                );
            app.world_mut().resource_mut::<Time>().advance_by(FRAME);
            app.update();
        }
        app.world()
            .resource::<EntityMotion>()
            .presentations
            .gait(ActorMotionIdentity {
                world_id: ID,
                incarnation: root.to_bits(),
            })
            .map(|presentation| presentation.gait)
    }

    #[test]
    fn a_watched_player_with_no_current_speed_walks_and_runs_as_at_its_base_speed() {
        for (yps, gait) in [(4.0, LocomotionGait::Run), (1.6, LocomotionGait::Walk)] {
            for speed in [0, 50] {
                assert_eq!(
                    watched_gait(speed, yps, None),
                    Some(gait),
                    "speed {speed} at {yps}"
                );
            }
        }
    }

    #[test]
    fn a_watched_mount_paces_from_its_base_speed() {
        let mount = Some(kuluu_snapshot::Mount::Other { mount_id: 1 });
        let mut rider = npc();
        rider.speed = 75;
        rider.speed_base = 50;
        rider.mount = mount;
        assert!((gait_base_speed(&rider, true) - 8.0).abs() < 1e-5);
        assert_eq!(watched_gait(75, 6.0, mount), Some(LocomotionGait::Run));
    }

    #[test]
    fn a_relayed_player_ends_a_run_with_a_walk_tail_like_the_reference() {
        const ID: u32 = 3;
        const FRAMES: usize = 200;
        // Just over one gameplay frame, so every update samples exactly one.
        const FRAME: Duration = Duration::from_nanos(33_333_334);
        for run in RECORDED_RUNS {
            let (mut app, _, _) = setup(false);
            app.add_systems(Update, predict_entities_system);
            let mut player = npc();
            player.id = ID;
            player.act_index = ID as u16;
            player.kind = EntityKind::Pc;
            player.speed = run.packet_speed;
            player.speed_base = 50;
            player.mount = run
                .mounted
                .then_some(kuluu_snapshot::Mount::Other { mount_id: 1 });
            app.world_mut()
                .resource_mut::<EntityTable>()
                .upsert(&player);
            let root = app.world_mut().spawn(Transform::default()).id();
            app.world_mut().spawn((
                WorldEntity {
                    id: ID,
                    act_index: ID as u16,
                    kind: EntityKind::Pc,
                },
                Transform::from_xyz(run.start_x, 0.0, 0.0),
                FfxiRenderRoot(root),
            ));
            let mut x = run.start_x;
            let mut gaits = Vec::with_capacity(FRAMES);
            for frame in 0..FRAMES {
                if let Some((_, report)) = run.reports.iter().find(|(at, _)| *at == frame) {
                    x = *report;
                }
                app.world_mut()
                    .resource_mut::<EntityPrediction>()
                    .observe_moved_by(
                        ID,
                        Vec3::new(x, 0.0, 0.0),
                        0,
                        run.packet_speed,
                        50,
                        Mover::Client {
                            mounted: run.mounted,
                        },
                    );
                app.world_mut().resource_mut::<Time>().advance_by(FRAME);
                app.update();
                gaits.push(
                    app.world()
                        .resource::<EntityMotion>()
                        .presentations
                        .gait(ActorMotionIdentity {
                            world_id: ID,
                            incarnation: root.to_bits(),
                        })
                        .map(|presentation| presentation.gait),
                );
            }
            let last_report = run.reports[run.reports.len() - 1].0;
            let last = |gait| {
                gaits
                    .iter()
                    .rposition(|seen| *seen == Some(gait))
                    .map(|frame| frame - last_report)
            };
            assert_eq!(
                last(LocomotionGait::Run),
                Some(run.last_run_frame),
                "mounted {}: {gaits:?}",
                run.mounted
            );
            assert_eq!(
                last(LocomotionGait::Walk),
                Some(run.last_walk_frame),
                "mounted {}: {gaits:?}",
                run.mounted
            );
            assert_eq!(gaits[FRAMES - 1], Some(LocomotionGait::Idle));
        }
    }

    #[test]
    fn host_pacing_preserves_gameplay_filter_and_one_motion_writer() {
        let mut results = Vec::new();
        for fps in [30, 60, 120] {
            let (mut app, wire, root) = setup(true);
            let basis = app.world().get::<Transform>(root).unwrap().rotation;
            for frame in 1..=fps {
                step(&mut app, wire, frame as f32 / fps as f32, 1.0 / fps as f32);
            }
            let motion = app.world().resource::<EntityMotion>();
            let actor = ActorMotionIdentity {
                world_id: 1,
                incarnation: root.to_bits(),
            };
            let presentation = *motion.presentations.get(actor).unwrap();
            assert_eq!(motion.by_id[&1].last_pos, presentation.render_position);
            let drawn = app.world().get::<ActorVisualPosition>(wire).unwrap().0;
            assert!(
                drawn.distance(presentation.render_position)
                    <= presentation
                        .render_position
                        .distance(presentation.render_position_after(2.0))
                        + 0.00001,
                "the drawn point is inside the next gameplay step"
            );
            assert!(motion.by_id[&1].moving);
            assert!(motion.by_id.contains_key(&2));
            assert!(motion.presentations.for_world_id(2).is_none());
            let parent = app.world().get::<Transform>(wire).unwrap();
            let child = app.world().get::<Transform>(root).unwrap();
            assert!(
                parent
                    .compute_affine()
                    .transform_point3(child.translation)
                    .distance(drawn)
                    < 0.00001
            );
            assert_eq!(child.rotation, basis);
            results.push(presentation);
        }
        for result in &results[1..] {
            assert!(result.render_position.distance(results[0].render_position) < 0.002);
            assert!((result.normalized_speed - results[0].normalized_speed).abs() < 0.0001);
        }
    }

    #[test]
    fn counter_arrivals_and_filtered_frames_survive_low_fps_and_hitches() {
        assert_counter_arrival_pacing(false);
    }

    #[test]
    fn grounded_counter_arrivals_sample_each_deadline_on_a_slope() {
        assert_counter_arrival_pacing(true);
    }

    fn assert_counter_arrival_pacing(slope: bool) {
        let mut results = Vec::new();
        for fps in [30, 15, 60, 120, 0] {
            let (mut app, wire, root) = setup(true);
            app.init_resource::<kuluu_render_gfx::dat_mzb::MzbCollisionGeometry>()
                .add_systems(
                    Update,
                    (predict_entities_system, ground_remote_movers_system).chain(),
                );
            if slope {
                let mut block =
                    kuluu_render_gfx::dat_mzb::ground_tests::slab_block(&[(0.0, Vec3::Y)]);
                for position in &mut block.positions {
                    position.y = 0.2 * position.x;
                }
                block
                    .tri_normals
                    .fill(Vec3::new(-0.2, 1.0, 0.0).normalize());
                app.insert_resource(kuluu_render_gfx::dat_mzb::MzbCollisionGeometry::from_block(
                    block,
                ));
            }
            {
                let mut prediction = app.world_mut().resource_mut::<EntityPrediction>();
                prediction.by_id.remove(&1);
                prediction.observe_counter_timed_npc(
                    1,
                    Vec3::ZERO,
                    0,
                    13,
                    50,
                    PositionUpdate {
                        counter: 0,
                        previous_counter: None,
                        revision: 1,
                        keeps_server_height: false,
                    },
                );
                prediction.observe_counter_timed_npc(
                    1,
                    Vec3::new(0.3, 0.0, 0.0),
                    0,
                    13,
                    50,
                    PositionUpdate {
                        counter: 21,
                        previous_counter: Some(0),
                        revision: 2,
                        keeps_server_height: false,
                    },
                );
            }
            let actor = ActorMotionIdentity {
                world_id: 1,
                incarnation: root.to_bits(),
            };
            let durations = if fps == 0 {
                (0..10)
                    .flat_map(|_| [10, 90, 5, 95].map(Duration::from_millis))
                    .collect::<Vec<_>>()
            } else {
                vec![Duration::from_secs_f32(1.0 / fps as f32); fps * 2]
            };
            let mut samples = Vec::new();
            for duration in durations {
                app.world_mut().resource_mut::<Time>().advance_by(duration);
                app.update();
                let prediction = app.world().resource::<EntityPrediction>();
                let authority = app.world().get::<Transform>(wire).unwrap().translation;
                assert_eq!(
                    authority.xz(),
                    prediction.by_id[&1].rendered_pos.xz(),
                    "presentation changed the arrival writer"
                );
                let height = if slope {
                    app.world()
                        .resource::<kuluu_render_gfx::dat_mzb::MzbCollisionGeometry>()
                        .ground_remote(
                            authority.xz(),
                            prediction.by_id[&1].server_pos.y,
                            kuluu_render_gfx::dat_mzb::RemoteGroundWindow::DEFAULT,
                        )
                        .expect("slope must provide a floor")
                } else {
                    0.0
                };
                assert_eq!(
                    authority.y, height,
                    "arrival must retain existing grounding"
                );
                let motion = app.world().resource::<EntityMotion>();
                samples.extend(
                    motion
                        .presentations
                        .pose_frames(actor)
                        .unwrap()
                        .iter()
                        .map(|f| f.presentation),
                );
            }
            assert_eq!(samples.len(), 60, "host pacing{fps}");
            results.push((fps, samples));
        }
        for (fps, samples) in &results[1..] {
            for (index, (expected, actual)) in results[0].1.iter().zip(samples).enumerate() {
                assert!(
                    actual.render_position.distance(expected.render_position) < 0.002,
                    "host{fps} sample{index} position {:?} vs {:?}",
                    actual.render_position,
                    expected.render_position
                );
                assert!(
                    (actual.normalized_speed - expected.normalized_speed).abs() < 0.0001,
                    "host{fps} sample{index} normalized speed {} vs {}",
                    actual.normalized_speed,
                    expected.normalized_speed
                );
                assert_eq!(actual.gait, expected.gait, "host{fps} sample{index} gait");
            }
        }
    }

    #[test]
    fn cutscene_disconnect_and_actor_replacement_release_owned_offsets() {
        let (mut app, wire, root) = setup(true);
        for frame in 1..=10 {
            step(&mut app, wire, frame as f32 * 0.05, 1.0 / 30.0);
        }
        assert!(
            app.world()
                .get::<Transform>(root)
                .unwrap()
                .translation
                .length()
                > 0.01
        );
        let drawn = |app: &App| app.world().get::<ActorVisualPosition>(wire).unwrap().0;
        let before = drawn(&app);
        app.world_mut()
            .resource_mut::<CutsceneActorState>()
            .touch(1);
        step(&mut app, wire, 0.5, 1.0 / 30.0);
        assert!(
            drawn(&app).distance(before) < 0.05,
            "an event take-over does not jump the model"
        );
        for _ in 0..30 {
            step(&mut app, wire, 0.5, 1.0 / 30.0);
        }
        assert_eq!(
            app.world().get::<Transform>(root).unwrap().translation,
            Vec3::ZERO
        );
        assert!(app
            .world()
            .resource::<EntityMotion>()
            .presentations
            .for_world_id(1)
            .is_none());
        assert!(app.world().get::<ActorVisualPosition>(wire).is_none());
        *app.world_mut().resource_mut::<CutsceneActorState>() = CutsceneActorState::default();
        step(&mut app, wire, 1.0, 1.0 / 30.0);
        let replacement = app.world_mut().spawn(Transform::default()).id();
        app.world_mut().get_mut::<FfxiRenderRoot>(wire).unwrap().0 = replacement;
        app.update();
        assert_eq!(
            app.world().get::<Transform>(root).unwrap().translation,
            Vec3::ZERO
        );
        let old = ActorMotionIdentity {
            world_id: 1,
            incarnation: root.to_bits(),
        };
        assert!(app
            .world()
            .resource::<EntityMotion>()
            .presentations
            .get(old)
            .is_none());
        assert_eq!(
            app.world().get::<ActorVisualPosition>(wire).unwrap().0,
            app.world().get::<Transform>(wire).unwrap().translation
        );
        app.world_mut().resource_mut::<SceneState>().snapshot.stage = Stage::Disconnected;
        app.update();
        assert_eq!(
            app.world()
                .get::<Transform>(replacement)
                .unwrap()
                .translation,
            Vec3::ZERO
        );
        assert!(app
            .world()
            .resource::<EntityMotion>()
            .presentations
            .for_world_id(1)
            .is_none());
    }

    #[test]
    fn authored_rotation_owner_withdraws_the_pose_and_keeps_the_drawn_point() {
        let (mut app, wire, _) = setup(true);
        step(&mut app, wire, 0.3, 1.0 / 30.0);
        let drawn = |app: &App| app.world().get::<ActorVisualPosition>(wire).unwrap().0;
        let before = drawn(&app);
        app.world_mut()
            .entity_mut(wire)
            .insert(crate::rotation_drives::ActorRotationDrives::default());
        app.update();
        // The update repeats the last time step, so the filter closes one frame of the gap.
        assert!(
            drawn(&app).distance(before) <= 0.3 * filter_fraction(2.0) + 0.0001,
            "the placement keeps its filter"
        );
        assert!(app
            .world()
            .resource::<EntityMotion>()
            .presentations
            .for_world_id(1)
            .is_none());
        app.world_mut()
            .entity_mut(wire)
            .remove::<crate::rotation_drives::ActorRotationDrives>();
        step(&mut app, wire, 0.4, 1.0 / 30.0);
        assert!(app.world().get::<ActorVisualPosition>(wire).is_some());
        assert!(app
            .world()
            .resource::<EntityMotion>()
            .presentations
            .for_world_id(1)
            .is_some());
        app.world_mut()
            .entity_mut(wire)
            .insert(crate::rotation_drives::PendingTurn::default());
        app.update();
        assert!(app
            .world()
            .resource::<EntityMotion>()
            .presentations
            .for_world_id(1)
            .is_none());
    }

    #[test]
    fn prepared_motion_owner_withdraws_the_pose_and_preserves_its_queue() {
        let (mut app, wire, root) = setup(true);
        for frame in 1..=10 {
            step(&mut app, wire, frame as f32 * 0.05, 1.0 / 30.0);
        }
        let before = app.world().get::<ActorVisualPosition>(wire).unwrap().0;
        let mut actor = crate::ffxi_actor_render::render_actor_stub(1);
        actor.enable_prepared_motion().unwrap();
        app.world_mut().entity_mut(root).insert(actor);
        step(&mut app, wire, 0.55, 1.0 / 30.0);
        assert!(app
            .world()
            .resource::<EntityMotion>()
            .presentations
            .gait(ActorMotionIdentity {
                world_id: 1,
                incarnation: root.to_bits(),
            })
            .is_some());
        let after = app.world().get::<ActorVisualPosition>(wire).unwrap().0;
        assert!((0.0..0.06).contains(&(after.x - before.x)));
        assert!(app
            .world()
            .resource::<EntityMotion>()
            .presentations
            .for_world_id(1)
            .is_none());
        assert!(app
            .world()
            .get::<crate::ffxi_actor_render::FfxiRenderActor>(root)
            .unwrap()
            .prepared_motions()
            .is_some());
    }

    #[test]
    fn a_chasing_mob_is_drawn_behind_its_arrival_point_and_engaging_does_not_jump_it() {
        for fps in [30, 60, 120] {
            let (mut app, wire, root) = setup(true);
            app.world_mut().get_mut::<WorldEntity>(wire).unwrap().kind = EntityKind::Mob;
            let mut mob = npc();
            mob.kind = EntityKind::Mob;
            mob.look = None;
            app.world_mut().resource_mut::<EntityTable>().upsert(&mob);
            let speed = 5.0;
            let step_yalms = speed / fps as f32;
            let mut drawn = Vec::new();
            for frame in 1..=2 * fps {
                if frame == fps {
                    mob.animation = ffxi_proto::decode::animation::ATTACK;
                    mob.bt_target_id = 9;
                    app.world_mut().resource_mut::<EntityTable>().upsert(&mob);
                }
                step(&mut app, wire, frame as f32 * step_yalms, 1.0 / fps as f32);
                let parent = app.world().get::<Transform>(wire).unwrap();
                let child = app.world().get::<Transform>(root).unwrap();
                drawn.push(
                    parent
                        .compute_affine()
                        .transform_point3(child.translation)
                        .x,
                );
            }
            // 0.875 per tick over 2-tick frames trails a steady mover by 1 / (1 - 0.875^2) frames.
            let lag = 2.0 * speed - drawn.last().unwrap();
            assert!((lag - 0.711).abs() < 0.02, "{fps} FPS lag {lag}");
            for pair in drawn[fps / 2..].windows(2) {
                let step = pair[1] - pair[0];
                assert!(
                    (step - step_yalms).abs() < 0.3 * step_yalms,
                    "{fps} FPS step {step}"
                );
            }
        }
    }

    #[test]
    fn a_running_mob_swings_with_the_forward_travel_routine_and_a_standing_one_does_not() {
        use crate::melee_swing::swing_travel_direction;
        use ffxi_actor::actor_state::Direction;
        let (mut app, wire, _) = setup(true);
        app.world_mut().get_mut::<WorldEntity>(wire).unwrap().kind = EntityKind::Mob;
        let mut mob = npc();
        mob.kind = EntityKind::Mob;
        mob.look = None;
        app.world_mut().resource_mut::<EntityTable>().upsert(&mob);
        step(&mut app, wire, 0.1, 1.0 / 30.0);
        step(&mut app, wire, 0.2, 1.0 / 30.0);
        let travel =
            |app: &App| swing_travel_direction(app.world().resource::<EntityMotion>(), 1, Some(2));
        assert_eq!(travel(&app), Direction::Forward);
        app.world_mut()
            .resource_mut::<EntityPrediction>()
            .by_id
            .get_mut(&1)
            .unwrap()
            .server_pos
            .x = 0.2;
        step(&mut app, wire, 0.2, 1.0 / 30.0);
        assert_eq!(travel(&app), Direction::None);
    }

    #[test]
    fn visual_position_publication_and_withdrawal_reach_same_frame_consumers() {
        #[derive(Resource, Default)]
        struct Seen(Option<Vec3>);
        fn observe(
            q: Query<Option<&ActorVisualPosition>, With<WorldEntity>>,
            mut seen: ResMut<Seen>,
        ) {
            seen.0 = q.iter().flatten().next().map(|visual| visual.0);
        }
        let (mut app, wire, _) = setup(true);
        app.init_resource::<Seen>()
            .add_systems(Update, observe.after(NpcPresentationMotionSet::Apply));
        step(&mut app, wire, 0.5, 1.0 / 30.0);
        assert_eq!(
            app.world().resource::<Seen>().0,
            app.world().get::<ActorVisualPosition>(wire).map(|p| p.0)
        );
        app.world_mut().entity_mut(wire).remove::<FfxiRenderRoot>();
        app.update();
        assert!(app.world().resource::<Seen>().0.is_none());
        assert!(app.world().get::<ActorVisualPosition>(wire).is_none());
    }

    #[test]
    fn a_held_actor_is_drawn_at_the_hold_and_returns_at_once() {
        for with_provider in [false, true] {
            let (mut app, wire, root) = setup(with_provider);
            let position = Vec3::new(5.0, 1.0, -2.0);
            app.world_mut().entity_mut(wire).insert(HeldAtTarget {
                position,
                heading_rad: None,
            });
            step(&mut app, wire, 0.3, 1.0 / 30.0);
            assert_eq!(
                app.world().get::<ActorVisualPosition>(wire).unwrap().0,
                position
            );
            let parent = *app.world().get::<Transform>(wire).unwrap();
            let child = app.world().get::<Transform>(root).unwrap().translation;
            assert!(parent.transform_point(child).distance(position) < 1e-4);
            app.world_mut().entity_mut(wire).remove::<HeldAtTarget>();
            step(&mut app, wire, 0.3, 1.0 / 30.0);
            let child = app.world().get::<Transform>(root).unwrap().translation;
            assert!(child.length() < 0.5, "the model is back: {child}");
        }
    }

    #[test]
    fn missing_arrival_provider_leaves_legacy_motion_and_root_placement() {
        let (mut app, wire, root) = setup(false);
        assert!(app.world().get::<ActorVisualPosition>(wire).is_none());
        step(&mut app, wire, 0.3, 1.0 / 30.0);
        assert!(app
            .world()
            .resource::<EntityMotion>()
            .presentations
            .for_world_id(1)
            .is_none());
        assert!(app
            .world()
            .resource::<EntityMotion>()
            .by_id
            .contains_key(&1));
        assert_eq!(
            app.world().get::<Transform>(root).unwrap().translation,
            Vec3::ZERO
        );
    }
}
