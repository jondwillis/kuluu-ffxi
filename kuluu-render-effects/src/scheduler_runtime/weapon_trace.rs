//! The coloured ribbon behind the blade of a weapon skill or dance: stage 0x2C with a resource of
//! kind 0x54. The reference rule is in docs/charts/effects-stages-and-commands-ignored.md.
//!
//! A ribbon belongs to the actor and not to the routine, so it outlives a routine that ends or
//! stops. It goes when it has faded, or when the reference would release the actor: the entity or
//! its model is gone, or the zone is left.

mod ribbon;

use bevy::camera::visibility::NoFrustumCulling;
use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::prelude::*;
use ffxi_dat::scheduler::StageKind;
use kuluu_render_actors::corpse_fade::{ActorDespawnSequence, DespawnPhase};
use kuluu_render_actors::cutscene_actor_state::{
    release_cutscene_actors, release_withheld_actors, EventActorReleased,
};
use kuluu_render_actors::despawn_sequence::SeenAlive;
use kuluu_render_actors::ffxi_actor_render::{tick_live_ffxi_actors, FfxiRenderRoot, PopTeardown};
use kuluu_render_actors::routine_timeline::{
    routine_delta_secs, stage_dat_assets, ActiveSchedulers, RoutineClock, SchedulerStageEvent,
};
use kuluu_render_core::components::InGameEntity;
use kuluu_render_core::effect_filter::EffectGate;
use kuluu_render_core::frame_clock::ROUTINE_FPS;
use kuluu_render_core::snapshot::EventLog;
use kuluu_render_gfx::action_assets::{assets_holding, ActionAssets, GlobalEffectDir};
use kuluu_render_gfx::dat_d3m::D3mBlendMode;
use kuluu_snapshot::ViewerEvent;

use super::{configure_routine_stage_order, RoutineStageSet};
use crate::ffxi_particle_material::{DepthSortAnchor, FfxiParticleMaterial, ParticleFog};
use crate::particle_sim::{
    release_effects_of_popped_actors, release_effects_of_released_event_actors, AttachQueries,
    D3mDrawPath,
};
use ribbon::{Ribbon, SIXTIETHS_PER_TICK};

/// Takes up the rounding of a host clock that runs at the reference rate, so each update there
/// gives one tick.
const TICK_TOLERANCE: f32 = 0.05;

/// Draws the ribbons that weapon trace stages start.
pub struct RoutineWeaponTracePlugin;

impl Plugin for RoutineWeaponTracePlugin {
    fn build(&self, app: &mut App) {
        configure_routine_stage_order(app);
        app.add_systems(
            Update,
            (
                end_traces_at_zone_change.before(RoutineStageSet::Clock),
                // The two release systems remove the markers that these read.
                end_traces_of::<PopTeardown>
                    .after(tick_live_ffxi_actors)
                    .before(release_effects_of_popped_actors),
                end_traces_of::<EventActorReleased>
                    .after(release_cutscene_actors)
                    .after(release_withheld_actors)
                    .before(release_effects_of_released_event_actors),
                spawn_weapon_traces.in_set(RoutineStageSet::Particles),
                advance_weapon_traces.in_set(RoutineStageSet::ParticleUpdate),
            ),
        );
    }
}

#[derive(Component)]
struct WeaponTraceDraw {
    owner: Entity,
    /// The model the ribbon started on. A look change replaces it.
    model: Option<Entity>,
    ribbon: Ribbon,
    /// Sixtieths of a second that no tick has used.
    pending: f32,
}

fn spawn_weapon_traces(
    mut events: MessageReader<SchedulerStageEvent>,
    gate: EffectGate,
    attach: AttachQueries,
    q_scheds: Query<&ActiveSchedulers>,
    q_assets: Query<&ActionAssets>,
    q_models: Query<&FfxiRenderRoot>,
    global: Option<Res<GlobalEffectDir>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<FfxiParticleMaterial>>,
    mut commands: Commands,
) {
    for ev in events.read() {
        let StageKind::WeaponTrace(stage) = ev.stage.stage.kind else {
            continue;
        };
        let scheds = q_scheds.get(ev.actor).ok();
        // The reference filter on a trace is not read; the ribbon follows the particles of its
        // routine.
        let exempt =
            scheds.is_some_and(|s| s.routine_relation_exempt(ev.identity.routine_instance));
        if !exempt && gate.removes(ev.actor, ev.target, ev.scheduler) {
            continue;
        }
        let id = ev.stage.stage.id;
        let path = assets_holding(
            stage_dat_assets(ev, scheds, q_assets.get(ev.actor).ok()),
            attach.model_assets(ev.actor),
            global.as_deref().map(|global| &global.assets),
            |assets| assets.weapon_trace(&id).is_some(),
        )
        .and_then(|assets| assets.weapon_trace(&id));
        let Some(path) = path else {
            continue;
        };
        let ribbon = Ribbon::new(path.clone(), stage, ev.stage.stage.duration_u32());
        let material = FfxiParticleMaterial::new(
            D3mBlendMode::Additive,
            None,
            ParticleFog::Off,
            0.0,
            false,
            D3mDrawPath::MmbUntextured,
            false,
        );
        commands.spawn((
            InGameEntity,
            Mesh3d(meshes.add(ribbon.mesh())),
            MeshMaterial3d(materials.add(material)),
            DepthSortAnchor(Vec3::ZERO),
            Transform::IDENTITY,
            Visibility::Hidden,
            NoFrustumCulling,
            NotShadowCaster,
            NotShadowReceiver,
            WeaponTraceDraw {
                owner: ev.actor,
                model: q_models.get(ev.actor).ok().map(|root| root.0),
                ribbon,
                pending: 0.0,
            },
        ));
    }
}

/// Moves each ribbon by whole reference frames and rebuilds its mesh. An owner without a pose
/// holds its ribbon still, as the reference does.
fn advance_weapon_traces(
    time: Res<Time>,
    routine_clock: Option<Res<RoutineClock>>,
    attach: AttachQueries,
    q_alive: Query<()>,
    q_models: Query<&FfxiRenderRoot>,
    q_sequence: Query<&ActorDespawnSequence, With<SeenAlive>>,
    mut traces: Query<(
        Entity,
        &mut WeaponTraceDraw,
        &Mesh3d,
        &mut DepthSortAnchor,
        &mut Visibility,
    )>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut commands: Commands,
) {
    let elapsed = routine_delta_secs(&time, routine_clock.as_deref()) * ROUTINE_FPS;
    for (entity, mut trace, mesh, mut anchor, mut visibility) in &mut traces {
        let owner = trace.owner;
        let released = !q_alive.contains(owner)
            || q_models.get(owner).ok().map(|root| root.0) != trace.model
            || q_sequence
                .get(owner)
                .is_ok_and(|sequence| sequence.phase == DespawnPhase::Disappeared);
        if released {
            commands.entity(entity).try_despawn();
            continue;
        }
        trace.pending += elapsed;
        if trace.pending + TICK_TOLERANCE < SIXTIETHS_PER_TICK {
            continue;
        }
        let frame = attach.trace_frame(owner);
        while trace.pending + TICK_TOLERANCE >= SIXTIETHS_PER_TICK {
            trace.pending -= SIXTIETHS_PER_TICK;
            if let Some(frame) = &frame {
                trace.ribbon.tick(frame);
            }
        }
        if trace.ribbon.ended() {
            commands.entity(entity).try_despawn();
            continue;
        }
        let Some(newest) = trace.ribbon.newest_outer() else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        anchor.set_if_neq(DepthSortAnchor(newest));
        visibility.set_if_neq(Visibility::Inherited);
        if let Some(mut drawn) = meshes.get_mut(&mesh.0) {
            *drawn = trace.ribbon.mesh();
        }
    }
}

/// Ends the ribbons of an actor that carries the release marker `M`.
fn end_traces_of<M: Component>(
    q_released: Query<(), With<M>>,
    traces: Query<(Entity, &WeaponTraceDraw)>,
    mut commands: Commands,
) {
    for (entity, trace) in &traces {
        if q_released.contains(trace.owner) {
            commands.entity(entity).try_despawn();
        }
    }
}

/// Ends every ribbon when the zone is left. The reference releases each actor then, the player
/// included.
fn end_traces_at_zone_change(
    events: Option<Res<EventLog>>,
    mut cursor: Local<u64>,
    traces: Query<Entity, With<WeaponTraceDraw>>,
    mut commands: Commands,
) {
    let Some(events) = events else {
        return;
    };
    let total = events.pushed_total;
    let first = total.saturating_sub(events.recent.len() as u64);
    let unread = (*cursor).max(first) - first;
    *cursor = total;
    let left_zone = events.recent.iter().skip(unread as usize).any(|event| {
        matches!(
            event,
            ViewerEvent::ZoneChanged { .. } | ViewerEvent::Disconnected { .. }
        )
    });
    if left_zone {
        for entity in &traces {
            commands.entity(entity).try_despawn();
        }
    }
}
