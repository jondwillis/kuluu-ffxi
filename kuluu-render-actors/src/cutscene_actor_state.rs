//! The actors a running cutscene changed, so the event end can restore them.

use std::collections::{HashMap, HashSet};

use bevy::prelude::*;

#[cfg(not(target_arch = "wasm32"))]
use crate::routine_timeline::{ActionTarget, ActiveSchedulers};
#[cfg(not(target_arch = "wasm32"))]
use kuluu_render_core::components::{CutsceneHidden, WorldEntity};
#[cfg(not(target_arch = "wasm32"))]
use kuluu_render_gfx::action_assets::ActionAssets;

/// Marks a wire entity whose model was released while the entity stays: at an event end, zone
/// change or disconnect because only the event had shown it, by the optional actor limit
/// ([`crate::actor_limit`]), or by a player option ([`release_withheld_actors`]). The effects layer ends what its routines started, then removes the
/// marker.
#[derive(Component, Debug, Clone, Copy)]
pub struct EventActorReleased;

/// Where a running event stands the model of an actor that has no skeleton, such as a furnishing
/// prop. A `None` keeps the server's value.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct EventModelPose {
    /// The origin of the model in world space, on the floor when the placement snapped to it.
    pub translation: Option<Vec3>,
    /// The turn about the DAT axes x, y and z in 4096ths of a circle. The y turn is the heading:
    /// a placement and opcode 0xD8 write the same word (reference 0x100B5DD0, 0x100BC060).
    pub turn: [Option<i32>; 3],
}

/// Tracks actors changed by the event VM. At event end, the session snapshot
/// supplies each actor's retained event pose or its server pose.
#[derive(Resource, Debug, Default)]
pub struct CutsceneActorState {
    touched: std::collections::HashSet<u32>,
    /// Server ids hidden by a running cutscene's EVENT_HIDE cue; cleared at CutsceneEnded.
    hidden: std::collections::HashSet<u32>,
    /// Server ids a running cutscene faded with 0x6C TRANSPAR (the
    /// crate::ffxi_actor_render::CutsceneTranspar and CutsceneOpacity
    /// components); cleared at CutsceneEnded.
    faded: std::collections::HashSet<u32>,
    /// Event flag bits the running cutscene set, by server id. The session's
    /// `event_actor_flags` is the readout owner, but its snapshot reaches the
    /// renderer on a separate channel from the cues. This copy applies the
    /// ActorFlag cues in stream order, so a placement reads the floor-snap hold
    /// as of its own opcode. Cleared at CutsceneEnded.
    event_flags: HashMap<u32, kuluu_snapshot::EventActorFlags>,
    /// The model flags that 0x95 and 0x96 left on each actor. They belong to the actor and not
    /// to the cutscene: the reference keeps +0x12C bit 0x80000 and bits 20-21 after the event
    /// end, until a script runs 0x96 or another 0x95, or the actor object goes (observed
    /// 2026-12-26, pin 4cb22de, zone 143 event 132).
    model_flags: HashMap<u32, kuluu_snapshot::EventActorFlags>,
    /// Server ids whose current event walk is an 0x5A spatial move. That handler
    /// runs no ground query, so its steps keep their height. Cleared at CutsceneEnded.
    spatial_walk: HashSet<u32>,
    /// The 0x91 animation speed of each server id, in yalms per second. It
    /// replaces the server's speed base for that actor's locomotion clip.
    /// Cleared at CutsceneEnded.
    animation_speeds: HashMap<u32, f32>,
    /// The event status of each server id, the `GameStatus` value that the script
    /// last wrote. It replaces the server's engaged state for the actor's pose.
    /// Cleared at CutsceneEnded.
    event_statuses: HashMap<u32, u8>,
    /// The placement count of each server id that an event placement cue moved.
    /// A placement is not travel, so the motion sampler drops the step of a
    /// frame whose count changed. Never cleared, so a count never repeats.
    placements: HashMap<u32, u32>,
    /// The event pose of each server id. The skinned actors take theirs from the entity transform.
    /// Cleared at CutsceneEnded.
    model_poses: HashMap<u32, EventModelPose>,
    /// The event walks of the running cutscene. Cleared at CutsceneEnded.
    walks: crate::event_walk::EventWalks,
}

impl CutsceneActorState {
    pub fn is_touched(&self, id: u32) -> bool {
        self.touched.contains(&id)
    }

    pub fn touch(&mut self, id: u32) {
        self.touched.insert(id);
    }

    pub fn hide(&mut self, id: u32) {
        self.hidden.insert(id);
    }

    pub fn unhide(&mut self, id: u32) {
        self.hidden.remove(&id);
    }

    pub fn fade(&mut self, id: u32) {
        self.faded.insert(id);
    }

    pub fn unfade(&mut self, id: u32) {
        self.faded.remove(&id);
    }

    pub fn is_empty(&self) -> bool {
        self.touched.is_empty()
            && self.hidden.is_empty()
            && self.faded.is_empty()
            && self.event_flags.is_empty()
            && self.spatial_walk.is_empty()
            && self.animation_speeds.is_empty()
            && self.event_statuses.is_empty()
            && self.model_poses.is_empty()
    }

    /// Apply one ActorFlag cue to the cutscene's flag copy for `id`.
    pub fn assign_event_flag(&mut self, id: u32, flag: kuluu_snapshot::EventActorFlag, set: bool) {
        self.event_flags
            .entry(id)
            .or_insert_with(|| kuluu_snapshot::EventActorFlags {
                id,
                ..Default::default()
            })
            .assign(flag, set);
        self.assign_model_flag(id, flag, set);
    }

    fn assign_model_flag(&mut self, id: u32, flag: kuluu_snapshot::EventActorFlag, set: bool) {
        use kuluu_snapshot::EventActorFlag::{ModelMode, ModelVariantHigh, ModelVariantLow};
        if !matches!(flag, ModelMode | ModelVariantLow | ModelVariantHigh) {
            return;
        }
        if flag == ModelMode && !set {
            self.model_flags.remove(&id);
            return;
        }
        self.model_flags
            .entry(id)
            .or_insert_with(|| kuluu_snapshot::EventActorFlags {
                id,
                ..Default::default()
            })
            .assign(flag, set);
    }

    /// The actor object of `id` is gone, so its model variant is gone too.
    pub fn forget_model_variant(&mut self, id: u32) {
        self.model_flags.remove(&id);
    }

    /// The flag bits the running cutscene's ActorFlag cues left on `id`, if any.
    pub fn event_flags_of(&self, id: u32) -> Option<kuluu_snapshot::EventActorFlags> {
        self.event_flags.get(&id).copied()
    }

    /// The event model variant of `id`, while 0x95 holds it in model mode.
    pub fn event_model_variant(&self, id: u32) -> Option<u8> {
        self.model_flags.get(&id)?.event_model_variant()
    }

    /// The event model variant of each actor that 0x95 holds in model mode.
    pub fn event_model_variants(&self) -> HashMap<u32, u8> {
        self.model_flags
            .iter()
            .filter_map(|(&id, flags)| Some((id, flags.event_model_variant()?)))
            .collect()
    }

    /// Records whether `id`'s current event walk is an 0x5A spatial move.
    pub fn set_spatial_walk(&mut self, id: u32, spatial: bool) {
        if spatial {
            self.spatial_walk.insert(id);
        } else {
            self.spatial_walk.remove(&id);
        }
    }

    pub fn is_spatial_walk(&self, id: u32) -> bool {
        self.spatial_walk.contains(&id)
    }

    /// Records the 0x91 animation speed of `id`. A speed that is not positive
    /// carries no authored pace and removes the record.
    pub fn set_animation_speed(&mut self, id: u32, yalms_per_second: f32) {
        if yalms_per_second > 0.0 {
            self.animation_speeds.insert(id, yalms_per_second);
        } else {
            self.animation_speeds.remove(&id);
        }
    }

    pub fn animation_speed(&self, id: u32) -> Option<f32> {
        self.animation_speeds.get(&id).copied()
    }

    pub fn set_event_status(&mut self, id: u32, status: u8) {
        self.event_statuses.insert(id, status);
    }

    /// Whether the event holds `id` in the battle idle; `None` when no script wrote its status.
    pub fn event_engaged(&self, id: u32) -> Option<bool> {
        self.event_statuses
            .get(&id)
            .map(|&status| status == ffxi_proto::decode::animation::ATTACK)
    }

    /// Records that an event placement cue moved `id` to a new spot at once. The motion sampler
    /// drops that frame's step; a walk of `id` moves to the place through [`Self::walks_mut`].
    pub fn record_placement(&mut self, id: u32) {
        let count = self.placements.entry(id).or_default();
        *count = count.wrapping_add(1);
    }

    /// Stands the model of `id` at `translation` with `heading`. Its x and z turns stay.
    pub fn place_model(&mut self, id: u32, translation: Vec3, heading: i32) {
        self.model_poses.entry(id).or_default().translation = Some(translation);
        self.turn_model(id, [None, Some(heading), None]);
    }

    /// Writes the axes of `turn` that hold a value.
    pub fn turn_model(&mut self, id: u32, turn: [Option<i32>; 3]) {
        let held = &mut self.model_poses.entry(id).or_default().turn;
        for (held, axis) in held.iter_mut().zip(turn) {
            *held = axis.or(*held);
        }
    }

    /// Gives the model of `id` its server heading again and no other turn.
    pub fn reset_model_turn(&mut self, id: u32) {
        if let Some(pose) = self.model_poses.get_mut(&id) {
            pose.turn = [None; 3];
        }
    }

    /// The pose that the running event gives the model of `id`, if it wrote one.
    pub fn model_pose(&self, id: u32) -> Option<EventModelPose> {
        self.model_poses.get(&id).copied()
    }

    pub fn walks(&self) -> &crate::event_walk::EventWalks {
        &self.walks
    }

    pub fn walks_mut(&mut self) -> &mut crate::event_walk::EventWalks {
        &mut self.walks
    }

    /// How many event placements moved `id`; 0 when none did.
    pub fn placement_count(&self, id: u32) -> u32 {
        self.placements.get(&id).copied().unwrap_or(0)
    }

    /// Whether the event hide flag holds `id`.
    pub fn is_hidden(&self, id: u32) -> bool {
        self.hidden.contains(&id)
    }

    pub fn hides_any(&self) -> bool {
        !self.hidden.is_empty()
    }

    pub fn is_faded(&self, id: u32) -> bool {
        self.faded.contains(&id)
    }

    /// Forgets every actor the cutscene touched, hid, faded or flagged. The model variants stay
    /// with their actors.
    pub fn clear(&mut self) {
        self.touched.clear();
        self.hidden.clear();
        self.faded.clear();
        self.event_flags.clear();
        self.spatial_walk.clear();
        self.animation_speeds.clear();
        self.event_statuses.clear();
        self.model_poses.clear();
        self.walks.clear();
    }
}

/// Takes the model of the wire entity `entity` while the entity stays: its load is cancelled,
/// its model root despawns, and [`EventActorReleased`] ends what its routines started. The
/// look dispatch builds a model again once nothing withholds the actor.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn release_actor_model(
    commands: &mut Commands,
    entity: Entity,
    id: u32,
    in_flight: Option<&mut crate::ffxi_actor_render::ActorLoadInFlight>,
    q_models: &Query<&crate::ffxi_actor_render::FfxiRenderRoot>,
    q_stepped: &Query<(), With<crate::ffxi_actor_render::ModelReadyStep>>,
) {
    if let Some(in_flight) = in_flight {
        in_flight.cancel(id);
    }
    if let Ok(model) = q_models.get(entity) {
        if q_stepped.contains(model.0) {
            commands
                .entity(entity)
                .try_insert(crate::ffxi_actor_render::ModelReadyKept);
        } else {
            // A model built since an earlier release cleared the marks, as the reference does.
            commands
                .entity(entity)
                .try_remove::<crate::ffxi_actor_render::ModelReadyKept>();
        }
        commands.entity(model.0).try_despawn();
    }
    commands.entity(entity).try_insert(EventActorReleased);
    commands.entity(entity).try_remove::<(
        crate::ffxi_actor_render::FfxiRenderRoot,
        crate::ffxi_actor_render::LookChangeGap,
        crate::ffxi_actor_render::LookChangeAbsent,
        crate::held_look_change::HeldLookAbsent,
        crate::look_resolver::RedirectedModel,
        kuluu_render_core::components::EntityModel,
        // The colour belongs to the model that is gone: the next one starts from its own.
        crate::routine_colour::RoutineActorColour,
        crate::routine_colour::RoutineColourLock,
    )>();
}

/// Takes the actor of each record that a player option withholds, `/hidetrust` among them. The
/// reference destroys the model object of a hidden alter ego and runs no per-frame actor step for
/// it (kuluu-render-core `CursorIgnores::hidden_ids`). The look dispatch builds the model again
/// after the option releases the record.
#[cfg(not(target_arch = "wasm32"))]
pub fn release_withheld_actors(
    mut commands: Commands,
    table: Option<Res<kuluu_render_core::entity_table::EntityTable>>,
    tracked: Res<crate::scene::TrackedEntities>,
    mut in_flight: Option<ResMut<crate::ffxi_actor_render::ActorLoadInFlight>>,
    q_built: Query<
        (),
        Or<(
            With<crate::ffxi_actor_render::FfxiRenderRoot>,
            With<kuluu_render_core::components::EntityModel>,
        )>,
    >,
    q_models: Query<&crate::ffxi_actor_render::FfxiRenderRoot>,
    q_stepped: Query<(), With<crate::ffxi_actor_render::ModelReadyStep>>,
) {
    let Some(table) = table else {
        return;
    };
    for record in table.iter().filter(|record| record.withheld()) {
        let id = record.entity.id;
        let Some(&entity) = tracked.by_id.get(&id) else {
            continue;
        };
        let loading = in_flight
            .as_ref()
            .is_some_and(|loads| loads.is_building(id));
        if loading || q_built.contains(entity) {
            release_actor_model(
                &mut commands,
                entity,
                id,
                in_flight.as_deref_mut(),
                &q_models,
                &q_stepped,
            );
        }
    }
}

/// CutsceneEnded (and the zone/disconnect belt-and-braces, mirroring drain_cutscene_events):
/// release every entity this cutscene moved back to its last server-authored position.
///
/// The event end does not cut an event routine that is still running: the Waypoint's `stp0`
/// starts when the menu result is chosen, before the end, and plays on after it
/// (docs/waypoint-activation-scheduler-observations-20261129.json rule 4). A cue's place in the
/// event log does not separate the two cases, because `stp0`'s cue precedes the end there too.
/// So CutsceneEnded removes only the event routines that have run their last stage, and keeps a
/// held pose only while the event routine that played it runs. It hands that pose back to the gait
/// pick under a blend. A zone change or a disconnect removes every event routine and pose at once.
#[cfg(not(target_arch = "wasm32"))]
pub fn release_cutscene_actors(
    events: Res<kuluu_render_core::snapshot::EventLog>,
    scene_state: Res<kuluu_render_core::snapshot::SceneState>,
    tracked: Res<crate::scene::TrackedEntities>,
    mut state: ResMut<CutsceneActorState>,
    mut cursor: Local<u64>,
    mut q_xform: Query<&mut Transform, With<WorldEntity>>,
    mut table: ResMut<kuluu_render_core::entity_table::EntityTable>,
    q_hidden: Query<Entity, With<CutsceneHidden>>,
    q_faded: Query<
        Entity,
        Or<(
            With<crate::ffxi_actor_render::CutsceneTranspar>,
            With<crate::ffxi_actor_render::CutsceneOpacity>,
        )>,
    >,
    mut q_scheds: Query<(Entity, &mut ActiveSchedulers), With<WorldEntity>>,
    q_children: Query<&Children>,
    mut q_actors: Query<&mut crate::ffxi_actor_render::FfxiRenderActor>,
    (q_models, q_stepped): (
        Query<&crate::ffxi_actor_render::FfxiRenderRoot>,
        Query<(), With<crate::ffxi_actor_render::ModelReadyStep>>,
    ),
    mut in_flight: Option<ResMut<crate::ffxi_actor_render::ActorLoadInFlight>>,
    mut commands: Commands,
    mut tracked_variants: Local<HashSet<u32>>,
) {
    let total = events.pushed_total;
    let first_global = total.saturating_sub(events.recent.len() as u64);
    let mut ended = false;
    let mut reset = false;
    // The later of an event start and an event end, zone change or disconnect.
    let mut release_models = None;
    for g in (*cursor).max(first_global)..total {
        match &events.recent[(g - first_global) as usize] {
            kuluu_snapshot::ViewerEvent::CutsceneStarted { .. } => release_models = Some(false),
            kuluu_snapshot::ViewerEvent::CutsceneEnded => {
                ended = true;
                release_models = Some(true);
            }
            kuluu_snapshot::ViewerEvent::ZoneChanged { .. }
            | kuluu_snapshot::ViewerEvent::Disconnected { .. } => {
                reset = true;
                release_models = Some(true);
            }
            _ => {}
        }
    }
    *cursor = total;
    if reset {
        state.model_flags.clear();
    }
    // A despawn takes the actor's model variant. An actor that is not tracked yet keeps it.
    let gone: Vec<u32> = tracked_variants
        .iter()
        .copied()
        .filter(|id| !tracked.by_id.contains_key(id))
        .collect();
    for id in gone {
        state.forget_model_variant(id);
    }
    *tracked_variants = state
        .model_flags
        .keys()
        .copied()
        .filter(|id| tracked.by_id.contains_key(id))
        .collect();
    if release_models == Some(false) {
        table.restore_event_actors();
    }
    if !ended && !reset {
        return;
    }
    table.clear_cutscene_shown();
    if release_models == Some(true) {
        let released = table.release_event_actors();
        if !released.is_empty() {
            tracing::info!(?released, "removing event-spawned actor models");
        }
        for id in released {
            state.forget_model_variant(id);
            let Some(&entity) = tracked.by_id.get(&id) else {
                continue;
            };
            release_actor_model(
                &mut commands,
                entity,
                id,
                in_flight.as_deref_mut(),
                &q_models,
                &q_stepped,
            );
        }
    }
    // A cutscene cast's Motion stage owns the caster's pose (the gate guard's
    // Signet arm-raise, research/XiEvents/OpCodes/0x0073.md, unverified). When
    // the event ends with its routine finished, the held action goes and the
    // pose pass blends to the gait pick on its next run. This runs even when no
    // entity was touched (the cast does not move the guard), so it precedes the
    // touched-only position reset below.
    for (entity, mut scheds) in q_scheds.iter_mut() {
        if !scheds
            .routines
            .iter()
            .any(|r| r.cutscene_motion_actor.is_some())
        {
            continue;
        }
        if reset {
            commands
                .entity(entity)
                .remove::<(ActiveSchedulers, ActionAssets, ActionTarget)>();
        } else {
            // The component stays even when this empties it: a routine an event cue queued this
            // frame may still land in it, and `tick_active_schedulers` removes an empty one.
            scheds
                .routines
                .retain(|r| r.cutscene_motion_actor.is_none() || !r.finished());
        }
        let event_routine_runs = !reset
            && scheds
                .routines
                .iter()
                .any(|r| r.cutscene_motion_actor.is_some());
        if event_routine_runs {
            continue;
        }
        if let Ok(children) = q_children.get(entity) {
            for &child in children {
                if let Ok(mut actor) = q_actors.get_mut(child) {
                    if reset {
                        actor.clear_cutscene_action();
                    } else {
                        actor.hand_back_event_action();
                    }
                }
            }
        }
    }
    release_orphaned_event_holds(reset, &tracked, &q_scheds, &q_children, &mut q_actors);
    if state.is_empty() {
        return;
    }
    for wire in &scene_state.snapshot.entities {
        if !state.is_touched(wire.id) {
            continue;
        }
        let Some(&entity) = tracked.by_id.get(&wire.id) else {
            continue;
        };
        if let Ok(mut t) = q_xform.get_mut(entity) {
            t.translation = kuluu_render_core::coords::ffxi_to_bevy(wire.pos);
            t.rotation = kuluu_render_core::coords::heading_to_quat(wire.heading);
        }
    }
    // Release every cutscene-hidden model so it reappears on its last server-authored
    // visibility (scene.rs apply_invis_flag_system owns Visibility from the next frame
    // once the marker is gone).
    for e in q_hidden.iter() {
        commands.entity(e).remove::<CutsceneHidden>();
    }
    // Drop every 0x6C fade and the opacity it set, so the actors draw opaque
    // again, as the session drops the event look and scale overrides. The
    // reference opacity after an event ends is not observed yet.
    for e in q_faded.iter() {
        commands.entity(e).remove::<(
            crate::ffxi_actor_render::CutsceneTranspar,
            crate::ffxi_actor_render::CutsceneOpacity,
        )>();
    }
    state.clear();
}

/// At the event end, release every loop-count-0 event motion that no running event routine played.
///
/// A running routine that has played no motion does not own the pose: the Waypoint's script ends
/// right after it starts `stp0`, and the device blends back to idle 40 frames before `stp0` plays
/// its motion (docs/event36-clip-and-wait-causes-implement-084c-w264-20261225.json).
///
/// Such a Motion stage completes at once and its hold outlives the routine
/// (`FfxiRenderActor::begin_event_motion`). The routine is then pruned after
/// `POST_FINISH_TTL_SECS`, so the routine pass in [`release_cutscene_actors`] cannot see it.
/// Zone 230 Daggao event 60 plays `tlk0` (`tlk?`, loop count 0, 173 frames) at its start and
/// ends on a message wait. The reference stands idle 2 s after that end; Kuluu held the loop.
/// Where retail releases the hold inside those 2 s is not observed.
/// The release blends to idle through the same handover as a motion that ran out.
///
/// The request to keep the last frame of one-shot motions ends with the event on every actor. No
/// later cue would end it when a routine outlives the event, and the actor would stand on that
/// frame. Such a routine still plays its clip to the end. The reference pose there is not observed.
///
/// The idle motion name of 0x5E and 0x6B ends here on every actor. The reference resets it on the
/// event's own actors only (FFXiMain.dll retail-2026-09 RVA 0xAE3F0); which others a 0x6B names
/// is not tracked.
#[cfg(not(target_arch = "wasm32"))]
fn release_orphaned_event_holds(
    reset: bool,
    tracked: &crate::scene::TrackedEntities,
    q_scheds: &Query<(Entity, &mut ActiveSchedulers), With<WorldEntity>>,
    q_children: &Query<&Children>,
    q_actors: &mut Query<&mut crate::ffxi_actor_render::FfxiRenderActor>,
) {
    for &entity in tracked.by_id.values() {
        let owned = !reset
            && q_scheds.get(entity).is_ok_and(|(_, scheds)| {
                scheds
                    .routines
                    .iter()
                    .any(|r| r.cutscene_motion_actor.is_some() && r.has_played_motion())
            });
        for &child in q_children.get(entity).into_iter().flatten() {
            if let Ok(mut actor) = q_actors.get_mut(child) {
                if !owned {
                    actor.release_unlimited_motion();
                }
                actor.release_event_motion_end();
                actor.release_event_idle();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Actor 17846786 in zone 261 event 36: 0xAC case 1 writes 1, then 0.
    #[test]
    fn the_event_status_sets_and_ends_the_battle_idle() {
        const ACTOR: u32 = 17_846_786;
        let mut state = CutsceneActorState::default();
        assert_eq!(state.event_engaged(ACTOR), None);
        state.set_event_status(ACTOR, 1);
        assert_eq!(state.event_engaged(ACTOR), Some(true));
        assert!(!state.is_empty());
        state.set_event_status(ACTOR, 0);
        assert_eq!(state.event_engaged(ACTOR), Some(false));
        state.clear();
        assert_eq!(state.event_engaged(ACTOR), None);
        assert!(state.is_empty());
    }

    #[test]
    fn a_place_keeps_the_turns_of_0xd8_and_takes_the_heading_over() {
        const PROP: u32 = 17_781_060;
        let mut state = CutsceneActorState::default();
        assert_eq!(state.model_pose(PROP), None);
        state.turn_model(PROP, [Some(1024), Some(2040), Some(432)]);
        state.place_model(PROP, Vec3::ONE, 1376);
        let pose = |turn| {
            Some(EventModelPose {
                translation: Some(Vec3::ONE),
                turn,
            })
        };
        assert_eq!(
            state.model_pose(PROP),
            pose([Some(1024), Some(1376), Some(432)])
        );
        state.turn_model(PROP, [None, Some(2040), None]);
        assert_eq!(
            state.model_pose(PROP),
            pose([Some(1024), Some(2040), Some(432)])
        );
        state.reset_model_turn(PROP);
        assert_eq!(state.model_pose(PROP), pose([None; 3]));
        assert!(!state.is_empty());
        state.clear();
        assert_eq!(state.model_pose(PROP), None);
        assert!(state.is_empty());
    }

    #[test]
    fn the_event_end_drops_the_animation_speed() {
        let mut state = CutsceneActorState::default();
        state.set_animation_speed(7, 10.0);
        assert_eq!(state.animation_speed(7), Some(10.0));
        assert_eq!(state.animation_speed(8), None);
        assert!(!state.is_empty());
        state.clear();
        assert_eq!(state.animation_speed(7), None);
        assert!(state.is_empty());
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn a_model_variant_lasts_until_0x96_or_the_actor_goes() {
        use kuluu_render_core::entity_table::EntityTable;
        use kuluu_render_core::snapshot::{EventLog, SceneState};
        use kuluu_snapshot::{EventActorFlag, ViewerEvent};

        let mut app = App::new();
        app.init_resource::<EventLog>()
            .init_resource::<SceneState>()
            .init_resource::<crate::scene::TrackedEntities>()
            .init_resource::<CutsceneActorState>()
            .init_resource::<EntityTable>()
            .add_systems(Update, release_cutscene_actors);
        let wire = app.world_mut().spawn_empty().id();
        for id in [1, 2] {
            app.world_mut()
                .resource_mut::<crate::scene::TrackedEntities>()
                .by_id
                .insert(id, wire);
        }
        let mode = |app: &mut App, id: u32, set: bool| {
            app.world_mut()
                .resource_mut::<CutsceneActorState>()
                .assign_event_flag(id, EventActorFlag::ModelMode, set);
        };
        let end = |app: &mut App, event: ViewerEvent| {
            app.world_mut().resource_mut::<EventLog>().push(event);
            app.update();
            let mut ids: Vec<u32> = app
                .world()
                .resource::<CutsceneActorState>()
                .event_model_variants()
                .into_keys()
                .collect();
            ids.sort_unstable();
            ids
        };
        mode(&mut app, 1, true);
        mode(&mut app, 2, true);
        app.world_mut()
            .resource_mut::<CutsceneActorState>()
            .assign_event_flag(1, EventActorFlag::ModelVariantLow, true);
        assert_eq!(end(&mut app, ViewerEvent::CutsceneEnded), [1, 2]);
        let kept = app.world().resource::<CutsceneActorState>();
        assert_eq!(kept.event_model_variants()[&1], 1);
        assert!(kept.event_flags_of(1).is_none(), "the other flag copy ends");

        mode(&mut app, 1, false);
        assert_eq!(end(&mut app, ViewerEvent::CutsceneEnded), [2], "0x96");
        app.world_mut()
            .resource_mut::<crate::scene::TrackedEntities>()
            .by_id
            .remove(&2);
        assert!(
            end(&mut app, ViewerEvent::CutsceneEnded).is_empty(),
            "despawn"
        );
        mode(&mut app, 1, true);
        let zone = ViewerEvent::ZoneChanged {
            from: Some(1),
            to: 2,
        };
        assert!(end(&mut app, zone).is_empty(), "zone change");
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn the_event_end_despawns_the_model_of_a_cutscene_only_npc() {
        use crate::ffxi_actor_render::FfxiRenderRoot;
        use kuluu_render_core::entity_table::EntityTable;
        use kuluu_render_core::snapshot::{EventLog, SceneState};
        use kuluu_snapshot::{status_type, Entity as WireEntity, EntityKind, Vec3, ViewerEvent};

        let npc = |id, status| WireEntity {
            id,
            act_index: 1,
            kind: EntityKind::Npc,
            name: None,
            pos: Vec3 {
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
            animation: 0,
            animationsub: 0,
            mount: None,
            status,
            char_flags: Default::default(),
            monstrosity: false,
            monster_name: None,
            costume: None,
            name_vis: None,
        };
        let mut app = App::new();
        app.init_resource::<EventLog>()
            .init_resource::<SceneState>()
            .init_resource::<crate::scene::TrackedEntities>()
            .init_resource::<CutsceneActorState>()
            .init_resource::<EntityTable>()
            .add_systems(Update, release_cutscene_actors);
        let spawn = |app: &mut App, id: u32, status: u8| {
            app.world_mut()
                .resource_mut::<EntityTable>()
                .upsert(&npc(id, status));
            let root = app.world_mut().spawn_empty().id();
            let wire = app.world_mut().spawn(FfxiRenderRoot(root)).id();
            app.world_mut()
                .resource_mut::<crate::scene::TrackedEntities>()
                .by_id
                .insert(id, wire);
            (wire, root)
        };
        let (gone, gone_root) = spawn(&mut app, 1, status_type::CUTSCENE_ONLY);
        app.world_mut()
            .entity_mut(gone_root)
            .insert(crate::ffxi_actor_render::ModelReadyStep);
        let (kept, kept_root) = spawn(&mut app, 2, status_type::CUTSCENE_ONLY);
        app.world_mut()
            .resource_mut::<EntityTable>()
            .upsert(&npc(2, status_type::NORMAL));
        app.world_mut()
            .resource_mut::<EventLog>()
            .push(ViewerEvent::CutsceneEnded);
        app.update();

        assert!(app.world().get_entity(gone_root).is_err());
        assert!(app.world().get::<FfxiRenderRoot>(gone).is_none());
        assert!(app
            .world()
            .get::<crate::ffxi_actor_render::ModelReadyKept>(gone)
            .is_some());
        assert!(app.world().get::<EventActorReleased>(gone).is_some());
        assert!(app.world().get::<EventActorReleased>(kept).is_none());
        assert!(app.world().get_entity(kept_root).is_ok());
        assert!(app.world().get::<FfxiRenderRoot>(kept).is_some());

        app.world_mut()
            .resource_mut::<EventLog>()
            .push(ViewerEvent::CutsceneStarted { event_id: 200 });
        app.update();
        assert!(!app
            .world()
            .resource::<EntityTable>()
            .get(1)
            .unwrap()
            .actor_released());
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn a_withheld_record_loses_its_model_and_a_released_one_is_left_to_load() {
        use crate::ffxi_actor_render::FfxiRenderRoot;
        use kuluu_render_core::entity_table::EntityTable;
        let wire = |id| kuluu_snapshot::Entity {
            id,
            act_index: id as u16,
            kind: kuluu_snapshot::EntityKind::Pet,
            name: None,
            pos: kuluu_snapshot::Vec3 {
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
            animation: 0,
            animationsub: 0,
            mount: None,
            status: 0,
            char_flags: Default::default(),
            monstrosity: false,
            monster_name: None,
            costume: None,
            name_vis: None,
        };
        let mut app = App::new();
        app.init_resource::<crate::scene::TrackedEntities>()
            .init_resource::<EntityTable>()
            .add_systems(Update, release_withheld_actors);
        let spawn = |app: &mut App, id: u32| {
            app.world_mut()
                .resource_mut::<EntityTable>()
                .upsert(&wire(id));
            let root = app.world_mut().spawn_empty().id();
            let entity = app.world_mut().spawn(FfxiRenderRoot(root)).id();
            app.world_mut()
                .resource_mut::<crate::scene::TrackedEntities>()
                .by_id
                .insert(id, entity);
            (entity, root)
        };
        let (hidden, hidden_root) = spawn(&mut app, 1);
        let (other, other_root) = spawn(&mut app, 2);
        for actor in [hidden, other] {
            app.world_mut()
                .entity_mut(actor)
                .insert(crate::routine_colour::RoutineActorColour::transparent());
        }
        app.world_mut()
            .resource_mut::<EntityTable>()
            .set_withheld(&std::collections::HashSet::from([1]));
        app.update();

        assert!(app.world().get_entity(hidden_root).is_err());
        assert!(app.world().get::<FfxiRenderRoot>(hidden).is_none());
        assert!(app.world().get::<EventActorReleased>(hidden).is_some());
        assert!(app.world().get_entity(other_root).is_ok());
        assert!(app.world().get::<FfxiRenderRoot>(other).is_some());
        assert!(app.world().get::<EventActorReleased>(other).is_none());
        let colour = |wire| {
            app.world()
                .get::<crate::routine_colour::RoutineActorColour>(wire)
                .is_some()
        };
        assert!(!colour(hidden), "the colour goes with the model");
        assert!(colour(other));

        app.world_mut()
            .entity_mut(hidden)
            .remove::<EventActorReleased>();
        app.update();
        assert!(
            app.world().get::<EventActorReleased>(hidden).is_none(),
            "a record without an actor is not released again"
        );
    }

    #[test]
    fn a_mount_hides_while_its_rider_is_hidden_by_the_cutscene() {
        use crate::actor_visibility::ActorVisibility;
        use crate::scene::{apply_invis_flag_system, mount_actor_id, TrackedEntities};
        const RIDER: u32 = 0x0104_6011;
        let mut app = App::new();
        app.init_resource::<kuluu_render_core::entity_table::EntityTable>()
            .init_resource::<TrackedEntities>()
            .add_systems(Update, apply_invis_flag_system);
        let mut spawn = |id| {
            let entity = app
                .world_mut()
                .spawn(WorldEntity {
                    id,
                    act_index: 0,
                    kind: kuluu_snapshot::EntityKind::Npc,
                })
                .id();
            app.world_mut()
                .resource_mut::<TrackedEntities>()
                .by_id
                .insert(id, entity);
            entity
        };
        let rider = spawn(RIDER);
        let mount = spawn(mount_actor_id(RIDER));
        app.world_mut().entity_mut(rider).insert(CutsceneHidden);
        app.update();
        let hidden = |app: &App| {
            app.world()
                .get::<ActorVisibility>(mount)
                .is_some_and(|visibility| visibility.hides_model())
        };
        assert!(hidden(&app));
        app.world_mut().entity_mut(rider).remove::<CutsceneHidden>();
        app.update();
        assert!(!hidden(&app));
    }
}
