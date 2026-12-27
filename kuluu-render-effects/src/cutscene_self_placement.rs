//! Draws the local player where a running event places it.
//!
//! Event 30023 (Mog House first talk) places the local player with 0xBA and
//! then turns it toward the Moogle with 0x4A. Its camera routes are in world
//! space and frame the player at the placed spot. The reference frames agree:
//! the two-shot shows the player at the placed distance, the low shot cuts off
//! its head, and the last close shot has no player in frame
//! (docs/event-mog-house-first-talk-observations.json).
//!
//! The placement is presentation only. The session keeps the server pose and
//! sends no position. The reference 0xBA leaves the event Moogle's movement
//! position at its spawn point; for the player that is not observed.
//!
//! The local player's movement during an event stays with the session's scene
//! lerp. When the session publishes a new self pose, that pose owns the player
//! again and the placement is dropped.
//!
//! A look-at cue (0x4A) turns the player even when the event did not place it.
//! Event 175 in Southern San d'Oria walks the player through the session's
//! scene lerp and then turns it toward Mayakov with 0x4A. Such a turn holds
//! only the facing, until the session publishes a new self pose.
//!
//! An event that draws its own scene map places the player inside that map.
//! Its scene map restore (0x35) drops the placement, so the zone map fades in
//! around the player at its server pose.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use kuluu_snapshot::{CutsceneActor, CutsceneCue, ViewerEvent};

use kuluu_render_actors::cutscene_actor_state::CutsceneActorState;
use kuluu_render_actors::scene::TrackedEntities;
use kuluu_render_core::components::{IsSelf, WorldEntity};
use kuluu_render_core::entity_table::EntityTable;
use kuluu_render_core::snapshot::{EventLog, SceneState};

/// The transform a running event holds the local player at, and the server
/// pose that was current when the event placed it.
#[derive(Resource, Debug, Default)]
pub struct CutsceneSelfPlacement {
    held: Option<HeldPlacement>,
    /// Turn routines that look-at turns of the local player selected and that
    /// have not started. The reference plays the turn's half walk on the player
    /// (docs/cs955-player-and-move-speed-20261221.json).
    turns: Vec<[u8; 4]>,
}

#[derive(Debug, Clone, Copy)]
struct HeldPlacement {
    /// `None` when a look-at turned the player without a placement.
    translation: Option<Vec3>,
    rotation: Quat,
    server_pose: kuluu_snapshot::Position,
}

impl CutsceneSelfPlacement {
    /// The held transform, if an event placed the local player.
    pub fn held(&self) -> Option<(Vec3, Quat)> {
        self.held
            .and_then(|h| h.translation.map(|translation| (translation, h.rotation)))
    }

    /// The held transform while `pose` is still the server pose the event
    /// placed from. A newer pose releases the placement later in the frame, so
    /// a reader that runs first treats it as already released.
    pub fn held_for_pose(&self, pose: &kuluu_snapshot::Position) -> Option<(Vec3, Quat)> {
        self.held
            .filter(|held| same_pose(&held.server_pose, pose))
            .and_then(|h| h.translation.map(|translation| (translation, h.rotation)))
    }

    fn place(&mut self, translation: Vec3, rotation: Quat, server_pose: kuluu_snapshot::Position) {
        self.held = Some(HeldPlacement {
            translation: Some(translation),
            rotation,
            server_pose,
        });
    }

    /// A facing applies only to a placed player. Without a placement the
    /// session's heading keeps the player's facing.
    fn face(&mut self, rotation: Quat) {
        if let Some(held) = self.held.as_mut() {
            held.rotation = rotation;
        }
    }

    /// Turns the player, placed or not. Without a placement the turn holds
    /// only the facing, from `server_pose` on.
    fn turn(&mut self, rotation: Quat, server_pose: kuluu_snapshot::Position) {
        match self.held.as_mut() {
            Some(held) => held.rotation = rotation,
            None => {
                self.held = Some(HeldPlacement {
                    translation: None,
                    rotation,
                    server_pose,
                })
            }
        }
    }

    /// Removes and returns the turn routines that wait to start on the player.
    pub fn take_turn_routines(&mut self) -> Vec<[u8; 4]> {
        std::mem::take(&mut self.turns)
    }

    /// The held facing, placed or not.
    fn rotation(&self) -> Option<Quat> {
        self.held.map(|h| h.rotation)
    }

    /// Drops the placement once the session publishes a different self pose.
    fn release_on_new_pose(&mut self, pose: &kuluu_snapshot::Position) {
        if self
            .held
            .is_some_and(|held| !same_pose(&held.server_pose, pose))
        {
            self.held = None;
        }
    }

    fn clear(&mut self) {
        self.held = None;
    }
}

/// The wire heading byte of a drawn yaw, in the basis of
/// `kuluu_render_actors::combat_stance::heading_to_rad`.
fn heading_byte(rotation: Quat) -> u8 {
    kuluu_render_actors::combat_stance::heading_byte_for_rad(-rotation.to_euler(EulerRot::YXZ).0)
}

fn same_pose(a: &kuluu_snapshot::Position, b: &kuluu_snapshot::Position) -> bool {
    a.heading == b.heading && a.pos.x == b.pos.x && a.pos.y == b.pos.y && a.pos.z == b.pos.z
}

pub(crate) fn names_local_player(actor: CutsceneActor, self_id: Option<u32>) -> bool {
    match actor {
        CutsceneActor::LocalPlayer => true,
        CutsceneActor::Entity { server_id } => Some(server_id) == self_id,
    }
}

/// Owns [`CutsceneSelfPlacement`]. Its system runs after the event's actor cues
/// place the other actors, so a look-at reads their placed positions, and before
/// the camera and the name plates read the player's transform.
pub struct CutsceneSelfPlacementPlugin;

impl Plugin for CutsceneSelfPlacementPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CutsceneSelfPlacement>().add_systems(
            Update,
            hold_cutscene_self_placement
                .after(kuluu_render_actors::scene::self_visual_yaw_system)
                .after(crate::scheduler_runtime::apply_cutscene_actor_cues)
                .before(kuluu_render_core::schedule_sets::ActorPresentationSet::Camera),
        );
    }
}

/// The event log and the scene state the placement reads.
#[derive(SystemParam)]
pub struct PlacementSources<'w> {
    events: Res<'w, EventLog>,
    scene: Option<Res<'w, SceneState>>,
    table: Option<Res<'w, EntityTable>>,
    tracked: Option<Res<'w, TrackedEntities>>,
}

/// Applies the event's place, face and look-at cues for the local player, then
/// writes the held transform over the prediction and facing writes.
pub fn hold_cutscene_self_placement(
    sources: PlacementSources,
    mut placement: ResMut<CutsceneSelfPlacement>,
    mut actor_state: Option<ResMut<CutsceneActorState>>,
    mut cursor: Local<u64>,
    mut q_self: Query<&mut Transform, With<IsSelf>>,
    q_others: Query<&Transform, (With<WorldEntity>, Without<IsSelf>)>,
) {
    let PlacementSources {
        events,
        scene,
        table,
        tracked,
    } = sources;
    let (Some(scene), Some(table), Some(tracked)) = (scene, table, tracked) else {
        *cursor = events.pushed_total;
        return;
    };
    let self_id = table.self_id();
    let pose = scene.snapshot.drawn_self_pos();
    // A pose the session published before this frame's cues releases an
    // earlier placement; a cue in this frame then places from this pose.
    placement.release_on_new_pose(&pose);

    let total = events.pushed_total;
    let first_global = total.saturating_sub(events.recent.len() as u64);
    for g in (*cursor).max(first_global)..total {
        match &events.recent[(g - first_global) as usize] {
            ViewerEvent::CutsceneEnded
            | ViewerEvent::ZoneChanged { .. }
            | ViewerEvent::Disconnected { .. }
            | ViewerEvent::Cutscene {
                cue: CutsceneCue::SceneMapRestore,
            } => placement.clear(),
            ViewerEvent::Cutscene { cue } => match *cue {
                CutsceneCue::ActorPlace {
                    actor,
                    x,
                    y,
                    z,
                    heading,
                } if names_local_player(actor, self_id) => {
                    placement.place(
                        crate::scheduler_runtime::event_to_world(x, y, z),
                        crate::scheduler_runtime::event_heading_to_quat(heading),
                        pose,
                    );
                    // The motion sampler then reads the snap as no travel.
                    if let (Some(state), Some(id)) = (actor_state.as_mut(), self_id) {
                        state.record_placement(id);
                    }
                }
                CutsceneCue::ActorFace { actor, heading }
                | CutsceneCue::ActorTurn { actor, heading }
                    if names_local_player(actor, self_id) =>
                {
                    placement.face(crate::scheduler_runtime::event_heading_to_quat(heading));
                }
                CutsceneCue::ActorLookAt { actor, target, .. }
                    if names_local_player(actor, self_id) =>
                {
                    let drawn = q_self.iter().next().map(|t| t.translation);
                    let Some(from) = placement.held().map(|(at, _)| at).or(drawn) else {
                        continue;
                    };
                    let target_id = match target {
                        CutsceneActor::LocalPlayer => continue,
                        CutsceneActor::Entity { server_id } => server_id,
                    };
                    let Some(to) = tracked
                        .by_id
                        .get(&target_id)
                        .and_then(|&e| q_others.get(e).ok())
                    else {
                        tracing::debug!(target_id, "self look-at: the target has no transform");
                        continue;
                    };
                    let dx = to.translation.x - from.x;
                    let dz = to.translation.z - from.z;
                    if dx.abs() > f32::EPSILON || dz.abs() > f32::EPSILON {
                        let rotation = crate::scheduler_runtime::look_at_rotation(dx, dz);
                        let before = placement
                            .rotation()
                            .or_else(|| q_self.iter().next().map(|t| t.rotation));
                        if let Some(routine) = before.and_then(|before| {
                            crate::scheduler_runtime::turn_routine_for(
                                heading_byte(before),
                                heading_byte(rotation),
                            )
                        }) {
                            placement.turns.push(routine);
                        }
                        tracing::debug!(
                            target_id,
                            before = ?before.map(heading_byte),
                            after = heading_byte(rotation),
                            turns = placement.turns.len(),
                            "self look-at"
                        );
                        placement.turn(rotation, pose);
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }
    *cursor = total;

    let Some(rotation) = placement.rotation() else {
        return;
    };
    let translation = placement.held().map(|(at, _)| at);
    for mut t in &mut q_self {
        if let Some(translation) = translation {
            t.translation = translation;
        }
        t.rotation = rotation;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SELF_ID: u32 = 0x0100_0010;
    const MOOGLE: u32 = 17_719_441;

    fn app() -> App {
        let mut app = App::new();
        app.init_resource::<EventLog>()
            .init_resource::<SceneState>()
            .init_resource::<EntityTable>()
            .init_resource::<TrackedEntities>()
            .init_resource::<CutsceneSelfPlacement>()
            .add_systems(Update, hold_cutscene_self_placement);
        app
    }

    fn world_entity(id: u32) -> WorldEntity {
        WorldEntity {
            id,
            act_index: 0,
            kind: kuluu_snapshot::EntityKind::Npc,
        }
    }

    fn push(app: &mut App, event: ViewerEvent) {
        app.world_mut().resource_mut::<EventLog>().push(event);
    }

    fn spawn_self(app: &mut App) -> Entity {
        app.world_mut()
            .spawn((IsSelf, world_entity(SELF_ID), Transform::default()))
            .id()
    }

    fn spawn_moogle(app: &mut App, at: Vec3) {
        let e = app
            .world_mut()
            .spawn((world_entity(MOOGLE), Transform::from_translation(at)))
            .id();
        app.world_mut()
            .resource_mut::<TrackedEntities>()
            .by_id
            .insert(MOOGLE, e);
    }

    fn place_self(app: &mut App, z: i32, heading: i32) {
        push(
            app,
            ViewerEvent::Cutscene {
                cue: CutsceneCue::ActorPlace {
                    actor: CutsceneActor::LocalPlayer,
                    x: 0,
                    y: 0,
                    z,
                    heading,
                },
            },
        );
    }

    fn translation(app: &App, e: Entity) -> Vec3 {
        app.world().get::<Transform>(e).unwrap().translation
    }

    /// Event 30023 places the player at event z -1000; Kuluu draws it there.
    #[test]
    fn an_event_place_holds_the_local_player_at_the_placed_spot() {
        let mut app = app();
        let me = spawn_self(&mut app);
        place_self(&mut app, -1000, 0);
        app.update();
        let want = crate::scheduler_runtime::event_to_world(0, 0, -1000);
        assert!((translation(&app, me) - want).length() < 1e-5);

        // The prediction writes the server spot every frame; the hold wins.
        app.world_mut()
            .get_mut::<Transform>(me)
            .unwrap()
            .translation = Vec3::ZERO;
        app.update();
        assert!((translation(&app, me) - want).length() < 1e-5);
    }

    /// cs 955 places the player at its start. The motion sampler must read that snap as no
    /// travel, so the place records itself on the actor state under the player's id.
    #[test]
    fn an_event_place_marks_the_local_player_as_placed() {
        let mut app = app();
        app.init_resource::<CutsceneActorState>();
        app.world_mut()
            .resource_mut::<EntityTable>()
            .set_self_id(Some(SELF_ID));
        spawn_self(&mut app);
        place_self(&mut app, -1000, 0);
        app.update();
        let state = app.world().resource::<CutsceneActorState>();
        assert_eq!(state.placement_count(SELF_ID), 1);
        assert!(
            !state.is_touched(SELF_ID),
            "the player's facing stays its own, not the cutscene's"
        );
    }

    #[test]
    fn the_event_end_releases_the_placement() {
        let mut app = app();
        let me = spawn_self(&mut app);
        place_self(&mut app, -1000, 0);
        app.update();
        push(&mut app, ViewerEvent::CutsceneEnded);
        app.world_mut()
            .get_mut::<Transform>(me)
            .unwrap()
            .translation = Vec3::ZERO;
        app.update();
        assert_eq!(translation(&app, me), Vec3::ZERO);
        assert!(app
            .world()
            .resource::<CutsceneSelfPlacement>()
            .held()
            .is_none());
    }

    /// The Ancestry Moogle event restores the zone map (0x35) before its fade-in
    /// and its end; the player must stand at its server pose for that fade-in.
    #[test]
    fn the_scene_map_restore_releases_the_placement() {
        let mut app = app();
        let me = spawn_self(&mut app);
        place_self(&mut app, 0, 0);
        app.update();
        push(
            &mut app,
            ViewerEvent::Cutscene {
                cue: CutsceneCue::SceneMapRestore,
            },
        );
        app.world_mut()
            .get_mut::<Transform>(me)
            .unwrap()
            .translation = Vec3::X;
        app.update();
        assert_eq!(translation(&app, me), Vec3::X);
    }

    /// A session MOVE or 0x37 snap publishes a new self pose; that pose then
    /// owns the player.
    #[test]
    fn a_new_session_self_pose_releases_the_placement() {
        let mut app = app();
        let me = spawn_self(&mut app);
        place_self(&mut app, -1000, 0);
        app.update();
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_pos
            .pos
            .x = 2.0;
        app.world_mut()
            .get_mut::<Transform>(me)
            .unwrap()
            .translation = Vec3::X;
        app.update();
        assert_eq!(translation(&app, me), Vec3::X);
    }

    #[test]
    fn a_look_at_turns_the_placed_player_toward_its_target() {
        let mut app = app();
        let me = spawn_self(&mut app);
        let from = crate::scheduler_runtime::event_to_world(0, 0, -1000);
        let moogle_at = crate::scheduler_runtime::event_to_world(0, 0, 1500);
        spawn_moogle(&mut app, moogle_at);
        place_self(&mut app, -1000, 0);
        push(
            &mut app,
            ViewerEvent::Cutscene {
                cue: CutsceneCue::ActorLookAt {
                    actor: CutsceneActor::LocalPlayer,
                    target: CutsceneActor::Entity { server_id: MOOGLE },
                    turn_step: true,
                },
            },
        );
        app.update();
        let forward = app.world().get::<Transform>(me).unwrap().rotation * Vec3::X;
        let want = (moogle_at - from).normalize();
        assert!(
            (forward - want).length() < 1e-4,
            "forward {forward:?}, want {want:?}"
        );
    }

    fn look_at_moogle(app: &mut App) {
        push(
            app,
            ViewerEvent::Cutscene {
                cue: CutsceneCue::ActorLookAt {
                    actor: CutsceneActor::LocalPlayer,
                    target: CutsceneActor::Entity { server_id: MOOGLE },
                    turn_step: true,
                },
            },
        );
    }

    /// Event 175 walks the player by the session's scene lerp, then turns it
    /// toward Mayakov. The turn holds the facing over the session's heading
    /// and leaves the drawn position to the session.
    #[test]
    fn a_look_at_turns_an_unplaced_player_and_keeps_its_position() {
        let mut app = app();
        let me = spawn_self(&mut app);
        let at = Vec3::new(1.0, 0.0, 0.0);
        app.world_mut()
            .get_mut::<Transform>(me)
            .unwrap()
            .translation = at;
        let moogle_at = Vec3::new(1.0, 0.0, 3.0);
        spawn_moogle(&mut app, moogle_at);
        look_at_moogle(&mut app);
        app.update();
        let want = (moogle_at - at).normalize();
        let forward = app.world().get::<Transform>(me).unwrap().rotation * Vec3::X;
        assert!((forward - want).length() < 1e-4, "forward {forward:?}");
        assert!(app
            .world()
            .resource::<CutsceneSelfPlacement>()
            .held()
            .is_none());

        // The facing write from the session heading runs each frame; the turn wins.
        let mut t = app.world_mut().get_mut::<Transform>(me).unwrap();
        t.rotation = Quat::IDENTITY;
        t.translation = Vec3::new(1.5, 0.0, 0.0);
        app.update();
        let t = app.world().get::<Transform>(me).unwrap();
        assert!((t.rotation * Vec3::X - want).length() < 1e-4);
        assert_eq!(t.translation, Vec3::new(1.5, 0.0, 0.0));
    }

    /// A new self pose from the session, such as a later walk, owns the
    /// facing again.
    #[test]
    fn a_new_self_pose_releases_an_unplaced_turn() {
        let mut app = app();
        let me = spawn_self(&mut app);
        spawn_moogle(&mut app, Vec3::new(0.0, 0.0, 3.0));
        look_at_moogle(&mut app);
        app.update();
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_pos
            .heading = 64;
        app.world_mut().get_mut::<Transform>(me).unwrap().rotation = Quat::IDENTITY;
        app.update();
        assert_eq!(
            app.world().get::<Transform>(me).unwrap().rotation,
            Quat::IDENTITY
        );
    }

    /// cs 955: each look-at that turns the player more than an eighth of a turn
    /// starts one turn routine (the reference plays wlk0 once); a look-at that
    /// keeps its facing starts none.
    #[test]
    fn a_look_at_queues_a_turn_routine_only_for_a_large_turn() {
        let mut app = app();
        spawn_self(&mut app);
        spawn_moogle(&mut app, Vec3::new(0.0, 0.0, 3.0));
        // The player faces +X; the Moogle is a quarter turn away.
        look_at_moogle(&mut app);
        app.update();
        let turns = app
            .world_mut()
            .resource_mut::<CutsceneSelfPlacement>()
            .take_turn_routines();
        assert_eq!(turns.len(), 1, "a quarter turn plays one turn routine");
        assert!(turns[0] == *b"@tl0" || turns[0] == *b"@tr0");
        look_at_moogle(&mut app);
        app.update();
        assert!(
            app.world_mut()
                .resource_mut::<CutsceneSelfPlacement>()
                .take_turn_routines()
                .is_empty(),
            "a look-at that keeps the facing plays none"
        );
    }

    /// Another actor's place cue does not move the local player.
    #[test]
    fn a_place_for_another_actor_leaves_the_player_alone() {
        let mut app = app();
        let me = spawn_self(&mut app);
        push(
            &mut app,
            ViewerEvent::Cutscene {
                cue: CutsceneCue::ActorPlace {
                    actor: CutsceneActor::Entity { server_id: MOOGLE },
                    x: 0,
                    y: 0,
                    z: 1500,
                    heading: 0,
                },
            },
        );
        app.update();
        assert_eq!(translation(&app, me), Vec3::ZERO);
    }
}
