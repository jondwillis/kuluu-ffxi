//! The runtime side of the scheduler's position proxy stages
//! ([`StageKind::PositionProxy`]): a copy of a routine's caster or target that its generators and
//! sounds are placed on instead of the actor.
//!
//! The rule is in docs/scheduler-position-proxy-stages-implement-d433-w189-20261226.json. One
//! copy is stored for each routine call and side, and [`attach_frame`] reads it where it reads
//! the live actor. A generator names its routine call, not a copy, so a stage that starts,
//! replaces or ends the copy also moves the generators that the call started before.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use super::*;
use ffxi_dat::scheduler::FixedHeight;

/// Owns the simulator and the proxies that place its generators. The proxies run between the tick
/// that emits the stages and the systems that place effects.
pub struct PositionProxyPlugin;

impl Plugin for PositionProxyPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ParticleSimulator>();
        app.init_resource::<PositionProxies>().add_systems(
            Update,
            (
                dispatch_position_proxy_stages
                    .after(crate::scheduler_runtime::tick_active_schedulers)
                    .after(crate::scheduler_runtime::RoutineStageSet::TargetChildren)
                    .before(spawn_particle_generators)
                    // Sounds stand on the proxies too, also in an app that draws no particles.
                    .before(crate::scheduler_runtime::RoutineStageSet::Sounds),
                release_position_proxies
                    .after(stop_generators_for_despawned_owners)
                    .before(track_attached_origins),
            ),
        );
    }
}

/// One routine call of one running routine: what a proxy stage covers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub(crate) struct RoutineScope {
    instance: u64,
    pub(super) call: u32,
}

impl RoutineScope {
    pub(super) fn parts(self) -> (u64, u32) {
        (self.instance, self.call)
    }

    pub(super) fn from_parts((instance, call): (u64, u32)) -> Self {
        Self { instance, call }
    }

    pub(crate) fn of(ev: &SchedulerStageEvent) -> Self {
        Self {
            instance: ev.identity.routine_instance,
            call: ev.stage.stage.routine_call,
        }
    }
}

/// The pose of the copied actor, taken once.
struct ProxyPose {
    joints: Vec<Mat4>,
    skeleton: Arc<ffxi_dat::skel::Skeleton>,
    root: bevy::math::Affine3A,
    facing_dir: f32,
    scale: f32,
    posed: bool,
    motionless: bool,
}

#[derive(Clone)]
pub(super) struct PositionProxy {
    /// The entity the routine runs on.
    host: Entity,
    source: Entity,
    follows_position: bool,
    /// The Bevy height of a proxy from 0x9C or 0x9D, which follows x and z only.
    fixed_y: Option<f32>,
    world: Vec3,
    yaw: Quat,
    host_bounds: Option<EffectHostBounds>,
    pose: Option<Arc<ProxyPose>>,
}

/// What one proxy stage does to the proxies of its routine call.
enum ProxyChange {
    Start(ProxySide, PositionProxy),
    End(ProxySide),
    /// Takes copies of the proxies that this caller has now.
    Inherit(RoutineScope),
}

impl PositionProxy {
    fn of_actor(
        host: Entity,
        source: Entity,
        follows_position: bool,
        fixed_height: Option<FixedHeight>,
        q: &AttachQueries<'_, '_>,
    ) -> Option<Self> {
        let actor = attach_actor(source, q)?;
        let pose = actor
            .pose
            .zip(render_holder(source, q))
            .map(|(pose, (holder, _))| {
                Arc::new(ProxyPose {
                    joints: pose.pose.to_vec(),
                    skeleton: Arc::clone(&holder.skeleton),
                    root: pose.root,
                    facing_dir: pose.facing_dir,
                    scale: pose.scale,
                    posed: pose.posed,
                    motionless: pose.motionless,
                })
            });
        Some(Self {
            host,
            source,
            follows_position,
            // FFXI heights grow downward.
            fixed_y: fixed_height.map(|height| -height.get()),
            world: actor.world,
            yaw: actor.yaw,
            host_bounds: actor.host_bounds,
            pose,
        })
    }

    fn world(&self, xf: &Query<&Transform>) -> Vec3 {
        let world = xf
            .get(self.source)
            .ok()
            .filter(|_| self.follows_position)
            .map_or(self.world, |xf| xf.translation);
        self.fixed_y.map_or(world, |y| world.with_y(y))
    }

    fn actor(&self, xf: &Query<&Transform>) -> AttachActor<'_> {
        let world = self.world(xf);
        let moved = bevy::math::Vec3A::from(world - self.world);
        AttachActor {
            world,
            fixed_height: self.fixed_y,
            yaw: self.yaw,
            host_bounds: self.host_bounds,
            pose: self.pose.as_ref().map(|pose| {
                let mut root = pose.root;
                root.translation += moved;
                AttachPose {
                    pose: &pose.joints,
                    skeleton: &pose.skeleton,
                    root,
                    facing_dir: pose.facing_dir,
                    scale: pose.scale,
                    posed: pose.posed,
                    motionless: pose.motionless,
                }
            }),
        }
    }
}

/// The live proxies of every running routine and of the effects that outlive one.
#[derive(Resource, Default)]
pub struct PositionProxies(pub(super) HashMap<(RoutineScope, ProxySide), PositionProxy>);

impl PositionProxies {
    /// Where the proxy of `side` stands, or `None` when the routine call uses the real actor.
    pub(crate) fn world(
        &self,
        scope: RoutineScope,
        side: ProxySide,
        xf: &Query<&Transform>,
    ) -> Option<Vec3> {
        Some(self.0.get(&(scope, side))?.world(xf))
    }
}

impl AttachQueries<'_, '_> {
    /// The proxy that stands in for `side` of the routine call `scope`.
    pub(super) fn proxied(
        &self,
        scope: Option<RoutineScope>,
        side: ProxySide,
    ) -> Option<AttachActor<'_>> {
        let proxy = self.proxies.as_ref()?.0.get(&(scope?, side))?;
        Some(proxy.actor(&self.xf))
    }

    pub(super) fn attach_caster(
        &self,
        owner: Entity,
        scope: Option<RoutineScope>,
    ) -> Option<AttachActor<'_>> {
        self.proxied(scope, ProxySide::Caster)
            .or_else(|| attach_actor(owner, self))
    }

    /// The target of a generator that `caster` attaches. A routine on its own actor, or with an
    /// untracked target, has that actor as its target too, and a caster proxy leaves this side
    /// on the real one.
    pub(super) fn attach_target<'a>(
        &'a self,
        target: AttachTarget,
        owner: Entity,
        caster: AttachActor<'a>,
    ) -> AttachActor<'a> {
        self.proxied(target.scope, ProxySide::Target)
            .or_else(|| attach_actor(target.entity.filter(|t| *t != owner)?, self))
            .or_else(|| {
                self.proxied(target.scope, ProxySide::Caster)
                    .and_then(|_| attach_actor(owner, self))
            })
            .unwrap_or(caster)
    }
}

/// Starts, replaces and ends the proxies that this frame's stages name. It runs before the
/// generators and sounds of the same frame are placed; a new proxy stands where its actor does.
pub fn dispatch_position_proxy_stages(
    mut events: MessageReader<SchedulerStageEvent>,
    q_action_target: Query<&crate::scheduler_runtime::ActionTarget>,
    mut world: ParamSet<(AttachQueries, ResMut<PositionProxies>)>,
) {
    let mut changes = Vec::new();
    {
        let attach = world.p0();
        for ev in events.read() {
            let scope = RoutineScope::of(ev);
            let change = match ev.stage.stage.kind {
                StageKind::PositionProxy {
                    side,
                    follows_position,
                    fixed_height,
                } => {
                    let source = match side {
                        ProxySide::Caster => ev.actor,
                        ProxySide::Target => ev
                            .target
                            .or_else(|| q_action_target.get(ev.actor).ok()?.0)
                            .unwrap_or(ev.actor),
                    };
                    PositionProxy::of_actor(
                        ev.actor,
                        source,
                        follows_position,
                        fixed_height,
                        &attach,
                    )
                    .map_or(ProxyChange::End(side), |proxy| {
                        ProxyChange::Start(side, proxy)
                    })
                }
                StageKind::PositionProxyEnd { side } => ProxyChange::End(side),
                StageKind::PositionProxyInherit { caller } => ProxyChange::Inherit(RoutineScope {
                    call: caller,
                    ..scope
                }),
                _ => continue,
            };
            changes.push((scope, change));
        }
    }
    if changes.is_empty() {
        return;
    }
    let mut proxies = world.p1();
    for (scope, change) in changes {
        match change {
            ProxyChange::Start(side, proxy) => {
                proxies.0.insert((scope, side), proxy);
            }
            ProxyChange::End(side) => {
                proxies.0.remove(&(scope, side));
            }
            ProxyChange::Inherit(caller) => {
                for side in [ProxySide::Caster, ProxySide::Target] {
                    if let Some(proxy) = proxies.0.get(&(caller, side)).cloned() {
                        proxies.0.insert((scope, side), proxy);
                    }
                }
            }
        }
    }
}

/// Whether `def` is attached to the actor on `side`. A generator that takes only its yaw from an
/// actor is attached to it too.
fn stands_on(def: &ParticleGeneratorDef, side: ProxySide) -> bool {
    use ffxi_dat::particle_gen::attach_mode as mode;
    match def.attach_mode {
        mode::UNATTACHED => false,
        mode::SOURCE | mode::SOURCE_REFERENCE_MATRIX => side == ProxySide::Caster,
        mode::TARGET => side == ProxySide::Target,
        _ => true,
    }
}

/// Drops the proxies that nothing uses any more: the routine has ended and none of its
/// generators is left. A proxy also ends with its source actor, and in the reference that
/// deletes the generators on it with their elements.
pub fn release_position_proxies(
    q_alive: Query<()>,
    q_scheds: Query<&ActiveSchedulers>,
    mut proxies: ResMut<PositionProxies>,
    mut sim: ResMut<ParticleSimulator>,
) {
    if proxies.0.is_empty() {
        return;
    }
    let used: HashSet<RoutineScope> = sim.generators.iter().filter_map(|g| g.scope).collect();
    let mut sourceless = HashSet::new();
    proxies.0.retain(|(scope, side), proxy| {
        if !q_alive.contains(proxy.source) {
            sourceless.insert((*scope, *side));
            return false;
        }
        used.contains(scope)
            || q_scheds
                .get(proxy.host)
                .is_ok_and(|scheds| scheds.runs_instance(scope.instance))
    });
    if !sourceless.is_empty() {
        sim.clear_where(|g| {
            g.scope.is_some_and(|scope| {
                [ProxySide::Caster, ProxySide::Target]
                    .into_iter()
                    .any(|side| sourceless.contains(&(scope, side)) && stands_on(&g.def, side))
            })
        });
    }
}
