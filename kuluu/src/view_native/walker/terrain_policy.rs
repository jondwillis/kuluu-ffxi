//! Exclusive terrain-policy selection. Shared obstacles remain in WalkerPlugin.
use super::obstacles::ObstacleSet;
use super::{
    reference_contact::ContactSource, HorizontalOutcome, StepResult, VerticalDecision, WalkMode,
    Walker,
};
use bevy::prelude::*;
use kuluu_render::dat_mzb::MzbCollisionGeometry;

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TerrainPolicy {
    Reference,
    #[default]
    Smoothed,
}

pub struct ReferenceTerrainCollisionPlugin;
pub struct SmoothedTerrainCollisionPlugin;
fn install(app: &mut App, policy: TerrainPolicy) {
    assert!(
        !app.world().contains_resource::<TerrainPolicy>(),
        "terrain collision requires exactly one policy owner"
    );
    app.insert_resource(policy);
}
/// Reject a composition that omits both terrain policy plugins. Dispatch reads `TerrainPolicy`
/// every fixed tick, so the app stops at startup and names the plugins it needs.
pub(crate) fn require_owner(app: &App) {
    assert!(
        app.world().contains_resource::<TerrainPolicy>(),
        "terrain collision requires exactly one policy owner: add \
         ReferenceTerrainCollisionPlugin or SmoothedTerrainCollisionPlugin"
    );
}
impl Plugin for ReferenceTerrainCollisionPlugin {
    fn build(&self, app: &mut App) {
        install(app, TerrainPolicy::Reference);
        super::reference_motion::cap_frame_time(app);
        app.init_resource::<kuluu_render::scene::SelfMotionCadence>();
        app.add_systems(
            FixedUpdate,
            publish_cadence
                .after(super::super::input::dispatch_movement_system)
                .before(super::super::input::apply_self_prediction_system),
        );
    }
}
impl Plugin for SmoothedTerrainCollisionPlugin {
    fn build(&self, app: &mut App) {
        install(app, TerrainPolicy::Smoothed);
    }
}

fn publish_cadence(
    locals: Option<ResMut<super::super::input::DispatchLocals>>,
    mut cadence: ResMut<kuluu_render::scene::SelfMotionCadence>,
) {
    let Some(mut locals) = locals else {
        *cadence = default();
        return;
    };
    if !locals.walker.reference.active {
        locals.walker.reference.reset();
    }
    cadence.enabled = locals.walker.reference.active;
    cadence.advanced = locals.walker.reference.advanced;
    cadence.frames += u64::from(cadence.advanced);
    // A frame with one update draws that update, not a blend from the one before it.
    cadence.elapsed = if locals.walker.reference.one_update_per_frame() {
        super::reference_motion::FRAME_SECONDS as f32
    } else {
        locals.walker.reference.elapsed as f32
    };
    cadence.period = super::reference_motion::FRAME_SECONDS as f32;
    cadence.span = locals.walker.reference.span;
}

/// Whether `KULUU_WALKER_BRANCH` is set. It enables the per-tick `walker_branch` log, which names
/// the owner that resolved each tick and why. A live-only difference from the DAT harness
/// usually shows there as a smoothed fallback or a geometry that is not ready.
fn trace_enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("KULUU_WALKER_BRANCH").is_some())
}

/// Resolve through one selected owner; compatibility cases reset queued motion.
#[allow(clippy::too_many_arguments)]
pub fn step(
    policy: TerrainPolicy,
    geom: &MzbCollisionGeometry,
    obstacles: &ObstacleSet,
    state: &mut Walker,
    x: f32,
    y: f32,
    z: f32,
    dx: f32,
    dy: f32,
    speed: f32,
    dt: f32,
    noclip: bool,
    geometry_ready: bool,
) -> StepResult {
    let feet = Vec3::new(x, -z, -y);
    let displacement = Vec3::new(dx, 0.0, -dy);
    let candidates_none = geometry_ready
        && geom
            .candidates(
                feet + Vec3::Y * 0.5,
                feet + displacement + state.reference.owed() + Vec3::Y * 0.5,
            )
            .is_none();
    if policy == TerrainPolicy::Smoothed || noclip || candidates_none {
        if trace_enabled() {
            tracing::info!(target: "walker_branch", branch = "smoothed", ?policy, noclip, candidates_none, geometry_ready, x = feet.x, h = feet.y, y = feet.z, dt);
        }
        let owed = state.reference.take_owed();
        state.reference.reset();
        return super::step::step(
            geom,
            obstacles,
            state,
            x,
            y,
            z,
            dx + owed.x,
            dy - owed.z,
            speed,
            dt,
            noclip,
            geometry_ready,
        );
    }
    if trace_enabled() {
        tracing::info!(target: "walker_branch", branch = "reference", ?policy, geometry_ready, x = feet.x, h = feet.y, y = feet.z, dt);
    }
    if !geometry_ready {
        let displacement = displacement + state.reference.take_owed();
        let actor_blocked = super::step::contact_blocks(
            &obstacles.mobs,
            obstacles.self_size,
            feet + displacement,
            dt,
            &mut state.contact,
        );
        let displacement = if actor_blocked {
            Vec3::ZERO
        } else {
            displacement
        };
        state.reference.reset();
        state.mode = WalkMode::Stopped;
        return StepResult {
            dx: displacement.x,
            dy: -displacement.z,
            feet_z: z,
            mode: state.mode,
            decision: VerticalDecision::NoGeometry,
            outcome: if actor_blocked {
                actor_outcome(state)
            } else {
                HorizontalOutcome::Moved
            },
        };
    }
    // What the tick is asked to travel, for its mode and outcome: a queued distance counts.
    let travel = displacement + state.reference.owed();
    let (displacement, dt) = match state.reference.catch_up() {
        super::reference_motion::CatchUp::None => (displacement, dt),
        super::reference_motion::CatchUp::Lead { ticks, seconds } => {
            (displacement * ticks, seconds as f32)
        }
        super::reference_motion::CatchUp::Follow => {
            return StepResult {
                dx: 0.0,
                dy: 0.0,
                feet_z: z,
                mode: state.mode,
                decision: VerticalDecision::Flat,
                outcome: HorizontalOutcome::NoInput,
            };
        }
    };
    // The actor contact runs per terrain frame against the move that frame applies, as the
    // reference does: one caller tick's share of a frame understates the move, so a per-tick test
    // let the frame land inside the contact radius. There the idle test kept spending the block
    // budget, and the walker went through after one short stop.
    let mut actor_blocked = false;
    let contact_seconds = if state.reference.low_rate_update() {
        dt
    } else {
        super::reference_motion::FRAME_SECONDS as f32
    };
    let source = super::door_contact::GeometryWithDoors {
        geom,
        doors: &obstacles.doors,
    };
    let contact = &mut state.contact;
    let (resolved, grounded, wall) =
        state
            .reference
            .advance_gated(&source, feet, displacement, dt, |from, requested| {
                let blocked = super::step::contact_blocks(
                    &obstacles.mobs,
                    obstacles.self_size,
                    from + requested,
                    contact_seconds,
                    contact,
                );
                actor_blocked |= blocked;
                blocked
            });
    state.mode = if grounded {
        if travel == Vec3::ZERO || actor_blocked {
            WalkMode::Stopped
        } else {
            WalkMode::Walking
        }
    } else {
        WalkMode::Airborne {
            vy: (resolved.y - feet.y) / dt,
        }
    };
    StepResult {
        dx: resolved.x - feet.x,
        dy: feet.z - resolved.z,
        feet_z: -resolved.y,
        mode: state.mode,
        decision: if !grounded {
            VerticalDecision::Airborne {
                vy: (resolved.y - feet.y) / dt,
            }
        } else if (resolved.y - feet.y).abs() > 0.0001 {
            VerticalDecision::SingleStep {
                up: resolved.y > feet.y,
            }
        } else {
            VerticalDecision::Flat
        },
        outcome: if actor_blocked {
            actor_outcome(state)
        } else if wall {
            HorizontalOutcome::Slid {
                ratio: Vec2::new(resolved.x - feet.x, resolved.z - feet.z).length()
                    / travel.length().max(1e-6),
            }
        } else if travel == Vec3::ZERO {
            HorizontalOutcome::NoInput
        } else {
            HorizontalOutcome::Moved
        },
    }
}
fn actor_outcome(state: &Walker) -> HorizontalOutcome {
    HorizontalOutcome::ActorContact {
        mob: state.contact.target().unwrap_or(0),
        contact: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn presentation_retains_endpoints_between_terrain_frames() {
        use super::super::super::input::{apply_self_prediction_system, LocalPlayerPrediction};
        use kuluu_render::{CurrRenderPos, PrevRenderPos};
        let mut app = App::new();
        app.init_resource::<LocalPlayerPrediction>();
        app.insert_resource(kuluu_render::scene::SelfMotionCadence {
            enabled: true,
            advanced: false,
            elapsed: 0.01,
            period: 1.0 / 30.0,
            frames: 0,
            ..Default::default()
        });
        let actor = app
            .world_mut()
            .spawn((
                kuluu_render::IsSelf,
                PrevRenderPos(Vec3::X),
                CurrRenderPos(Vec3::X * 2.0),
            ))
            .id();
        {
            let mut prediction = app.world_mut().resource_mut::<LocalPlayerPrediction>();
            prediction.initialized = true;
            prediction.pos = Vec3::X * 3.0;
        }
        app.add_systems(Update, apply_self_prediction_system);
        app.update();
        assert_eq!(app.world().get::<PrevRenderPos>(actor).unwrap().0, Vec3::X);
        assert_eq!(
            app.world().get::<CurrRenderPos>(actor).unwrap().0,
            Vec3::X * 2.0
        );
        app.world_mut()
            .resource_mut::<kuluu_render::scene::SelfMotionCadence>()
            .advanced = true;
        app.update();
        assert_eq!(
            app.world().get::<PrevRenderPos>(actor).unwrap().0,
            Vec3::X * 2.0
        );
        assert_eq!(
            app.world().get::<CurrRenderPos>(actor).unwrap().0,
            Vec3::X * 3.0
        );
    }
    #[test]
    fn unavailable_geometry_holds_height_and_clears_pending_motion() {
        let mut walker = Walker::default();
        let result = step(
            TerrainPolicy::Reference,
            &MzbCollisionGeometry::default(),
            &ObstacleSet::default(),
            &mut walker,
            1.0,
            2.0,
            3.0,
            0.1,
            0.2,
            5.1,
            1.0 / 60.0,
            false,
            false,
        );
        assert_eq!(result.feet_z, 3.0);
        assert_eq!(result.dx, 0.1);
        assert!(!walker.reference.active);
        assert!(matches!(result.decision, VerticalDecision::NoGeometry));
    }
    #[test]
    fn inactive_dispatch_clears_pending_motion_and_cadence() {
        let mut app = App::new();
        app.add_plugins(ReferenceTerrainCollisionPlugin);
        app.init_resource::<super::super::super::input::DispatchLocals>();
        app.world_mut()
            .resource_mut::<super::super::super::input::DispatchLocals>()
            .walker
            .reference
            .elapsed = 0.02;
        app.world_mut().run_schedule(FixedUpdate);
        assert_eq!(
            app.world()
                .resource::<super::super::super::input::DispatchLocals>()
                .walker
                .reference
                .elapsed,
            0.0
        );
        assert!(
            !app.world()
                .resource::<kuluu_render::scene::SelfMotionCadence>()
                .enabled
        );
    }
    #[test]
    fn selecting_smoothed_omits_reference_cadence() {
        let mut app = App::new();
        app.add_plugins(SmoothedTerrainCollisionPlugin);
        assert_eq!(
            *app.world().resource::<TerrainPolicy>(),
            TerrainPolicy::Smoothed
        );
        assert!(!app
            .world()
            .contains_resource::<kuluu_render::scene::SelfMotionCadence>());
    }
    #[test]
    fn reference_installs_one_owner() {
        let mut app = App::new();
        app.add_plugins(ReferenceTerrainCollisionPlugin);
        assert_eq!(
            *app.world().resource::<TerrainPolicy>(),
            TerrainPolicy::Reference
        );
    }
    #[test]
    #[should_panic(expected = "exactly one policy owner")]
    fn conflicting_owners_are_rejected() {
        App::new().add_plugins((
            ReferenceTerrainCollisionPlugin,
            SmoothedTerrainCollisionPlugin,
        ));
    }
}
