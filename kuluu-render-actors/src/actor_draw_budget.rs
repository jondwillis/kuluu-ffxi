//! Config > Misc. Character Models Displayed: caps how many actor bodies the
//! view submits per frame.
//!
//! Counted actors are ranked near to far with one bubble-sort pass per frame,
//! so a still scene settles on a stable order. The farthest counted bodies
//! beyond the limit are left out of the camera's mesh list. Only the body
//! meshes are filtered. Entity Transforms, name plates and shadow casters keep
//! their own owners.
//!
//! The reference gives a body to at most [`ACTOR_BODY_LIMIT`] actors, nearest to
//! the local player first, whatever Config says
//! (docs/actor-body-limit-paired-implement-084c-w776-20261226.json).
//! Doors, lifts and ships always have one and take places in that count. An
//! actor past the limit keeps its entity record, name plate and target data, but
//! takes no budget position and no mesh.
//!
//! An actor that takes part in the running event always has a body. In a scene
//! map (opcode 0x34) such actors stand hundreds of yalms from the player's zone
//! position, and the reference draws them
//! (docs/monarch-linn-cs15-scene-camera-20261215.json).
//!
//! The reference view test of an actor body tests the top, bottom and left
//! planes of the view, each with its own margin, and has no right plane. A body
//! is in view when its middle is not behind the camera and lies no farther than
//! [`ACTOR_TOP_MARGIN`], [`ACTOR_BOTTOM_MARGIN`] or [`ACTOR_LEFT_MARGIN`] outside
//! those planes. Body meshes therefore skip Bevy frustum culling, and this pass
//! leaves out the bodies that fail the reference test.
//!
//! A body whose base motion slot has never held a motion
//! (`ffxi_actor_render::MotionSlot`) keeps its budget position but draws
//! nothing: the reference still calls the model draw for it and that call submits no
//! primitives (docs/monster-motionless-body-observations-20261220.json).

use std::any::TypeId;
use std::collections::{HashMap, HashSet};

use bevy::camera::primitives::Aabb;
use bevy::camera::visibility::{
    InheritedVisibility, NoFrustumCulling, VisibilitySystems, VisibleEntities,
};
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use crate::cutscene_actor_state::CutsceneActorState;
use crate::event_other_pcs::EventOtherPcHide;
use crate::ffxi_actor_render::{FfxiActorMeshChild, FfxiRenderActor, FfxiRenderRoot};
use kuluu_render_core::components::{IsSelf, WorldEntity};
use kuluu_render_core::entity_table::EntityTable;
use kuluu_render_core::snapshot::EventLog;
use kuluu_render_core::view_camera::{reference_projection_aspect, OperatorCamera};
use kuluu_snapshot::{EntityKind, EntityLook};

/// Slider range of the Config > Misc. field.
pub const MIN_LIMIT: u16 = 25;
pub const MAX_LIMIT: u16 = 50;

/// How many actors can have a body at once
/// (docs/actor-body-limit-paired-implement-084c-w776-20261226.json).
pub const ACTOR_BODY_LIMIT: usize = 50;

/// Ground distance from which actors compete for a body as equals, and the higher slot index goes
/// first. At the limit the reference gave a body at 46.3 yalms and none at 43.6.
const ACTOR_BODY_RANK_YALMS: f32 = 40.0;

/// Distance, in yalms, a body middle may sit outside the top plane and still draw.
/// A body 0.08 outside was called and one 1.01 outside was hidden at the same
/// camera, so the value lies inside that bracket.
pub const ACTOR_TOP_MARGIN: f32 = 0.5;

/// Distance, in yalms, a body middle may sit outside the bottom plane and still
/// draw. Hume bodies were called up to 1.12 outside and hidden from 1.66.
pub const ACTOR_BOTTOM_MARGIN: f32 = 1.4;

/// Distance, in yalms, a body middle may sit outside the left plane and still
/// draw. The plane uses the drawn horizontal extent of the reference projection.
/// Bodies were called up to 0.80 outside and hidden from 0.89, at depths 8 to 15,
/// on the floor and 6 yalms below, with the camera turned either way.
/// Bodies far outside the right edge are still called, so there is no right plane.
pub const ACTOR_LEFT_MARGIN: f32 = 0.85;

/// Half-diagonal, in yalms, up to which the view test treats a body as the
/// measured player-sized sphere. A larger body (Promathia legs show while the
/// middle sits far above the view) widens the margins by the excess.
pub const ACTOR_BODY_RADIUS: f32 = 1.4;

/// Orders the budget pass after Bevy classifies camera visibility.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ActorDrawBudgetSet;

/// Baseline owner of the Character Models Displayed threshold.
pub struct ActorDrawBudgetPlugin;

impl Plugin for ActorDrawBudgetPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CharacterModelsLimit>()
            .init_resource::<ActorDrawOrder>()
            .configure_sets(
                PostUpdate,
                ActorDrawBudgetSet.after(VisibilitySystems::CheckVisibility),
            )
            .add_systems(
                PostUpdate,
                (
                    skip_frustum_culling_for_bodies.before(VisibilitySystems::CheckVisibility),
                    apply_actor_draw_budget.in_set(ActorDrawBudgetSet),
                ),
            );
    }
}

/// How many counted actors the view may show. The config page writes it.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq)]
pub struct CharacterModelsLimit(pub u16);

impl Default for CharacterModelsLimit {
    fn default() -> Self {
        Self(MAX_LIMIT)
    }
}

/// On an actor whose body meshes the budget leaves out of the view.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct BudgetCulled;

/// On an actor whose body passed the reference view test last. An actor behind the camera keeps
/// the answer it had. The idle equipment effects
/// ([`crate::ffxi_actor_render::equipment_idle`]) read it.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct BodyInView;

/// Near-to-far ranking kept across frames, plus the actors whose body has
/// already been shown once.
#[derive(Resource, Debug, Default)]
pub struct ActorDrawOrder {
    order: Vec<Entity>,
    shown: HashSet<Entity>,
}

impl ActorDrawOrder {
    /// Drops actors without a key, puts new ones at the head, then runs one
    /// bubble pass ascending on the key.
    fn advance(&mut self, keys: &HashMap<Entity, f32>) {
        self.order.retain(|e| keys.contains_key(e));
        self.shown.retain(|e| keys.contains_key(e));
        let known: HashSet<Entity> = self.order.iter().copied().collect();
        let mut fresh: Vec<Entity> = keys
            .keys()
            .copied()
            .filter(|e| !known.contains(e))
            .collect();
        fresh.sort();
        self.order.splice(0..0, fresh);
        for i in 1..self.order.len() {
            if keys[&self.order[i - 1]] > keys[&self.order[i]] {
                self.order.swap(i - 1, i);
            }
        }
    }

    /// Returns the counted actors to leave out. `counted` says whether an
    /// actor takes a position. `exempt` actors take one and always draw.
    fn walk(
        &mut self,
        limit: u16,
        counted: impl Fn(Entity) -> bool,
        exempt: impl Fn(Entity) -> bool,
    ) -> HashSet<Entity> {
        let mut culled = HashSet::new();
        let mut position: u16 = 0;
        for &e in &self.order {
            if !counted(e) {
                continue;
            }
            position += 1;
            if exempt(e) || position < limit || !self.shown.contains(&e) {
                self.shown.insert(e);
            } else {
                culled.insert(e);
            }
        }
        culled
    }
}

/// An actor that wants one of the [`ACTOR_BODY_LIMIT`] places.
#[derive(Debug, Clone, Copy)]
struct BodyClaim {
    actor: Entity,
    act_index: u16,
    /// Ground distance from the local player.
    yalms: f32,
    /// The local player or an event participant, which has a body whatever the count is.
    first: bool,
}

/// True for the looks whose actor the reference builds before it counts the others.
fn always_has_body(look: Option<&EntityLook>) -> bool {
    matches!(
        look,
        Some(EntityLook::Door { .. } | EntityLook::Transport { .. })
    )
}

/// The claims that get no body when `always_built` places are already taken.
fn actors_without_body(always_built: usize, mut claims: Vec<BodyClaim>) -> HashSet<Entity> {
    let places = ACTOR_BODY_LIMIT.saturating_sub(always_built);
    if claims.len() <= places {
        return HashSet::new();
    }
    let rank = |claim: &BodyClaim| claim.yalms.min(ACTOR_BODY_RANK_YALMS);
    claims.sort_by(|a, b| {
        b.first
            .cmp(&a.first)
            .then_with(|| rank(a).total_cmp(&rank(b)))
            .then_with(|| b.act_index.cmp(&a.act_index))
    });
    claims
        .iter()
        .skip(places)
        .filter(|claim| !claim.first)
        .map(|claim| claim.actor)
        .collect()
}

struct Body {
    parts: Vec<Entity>,
    key: f32,
    visible: bool,
    min: Vec3,
    max: Vec3,
}

/// Lets the reference view test, not Bevy's frustum, decide body visibility.
fn skip_frustum_culling_for_bodies(
    bodies: Query<Entity, (With<FfxiActorMeshChild>, Without<NoFrustumCulling>)>,
    mut commands: Commands,
) {
    for part in &bodies {
        commands.entity(part).insert(NoFrustumCulling);
    }
}

/// The camera pose and half-angle tangents for the reference view test.
struct ViewTest {
    eye: Vec3,
    forward: Vec3,
    up: Vec3,
    right: Vec3,
    /// Vertical half-angle tangent; `None` for a projection without one.
    half_tan: Option<f32>,
    /// Horizontal half-angle tangent of the drawn view.
    half_tan_x: Option<f32>,
}

impl ViewTest {
    /// True when the middle of `min`..`max` lies behind the camera.
    fn behind(&self, min: Vec3, max: Vec3) -> bool {
        ((min + max) * 0.5 - self.eye).dot(self.forward) < 0.0
    }

    /// True when a body with world bounds `min`..`max` passes the reference test.
    fn admits(&self, min: Vec3, max: Vec3) -> bool {
        let rel = (min + max) * 0.5 - self.eye;
        let depth = rel.dot(self.forward);
        // A body larger than the measured ones reaches farther from its middle.
        let reach = ((max - min).length() * 0.5 - ACTOR_BODY_RADIUS).max(0.0);
        if depth + reach < 0.0 {
            return false;
        }
        let Some(t) = self.half_tan else {
            return true;
        };
        let up = rel.dot(self.up);
        let norm = (1.0 + t * t).sqrt();
        let top = (t * depth - up) / norm;
        let bottom = (t * depth + up) / norm;
        let left = self.half_tan_x.is_none_or(|tx| {
            (tx * depth + rel.dot(self.right)) / (1.0 + tx * tx).sqrt()
                >= -(ACTOR_LEFT_MARGIN + reach)
        });
        top >= -(ACTOR_TOP_MARGIN + reach) && bottom >= -(ACTOR_BOTTOM_MARGIN + reach) && left
    }
}

fn extend_bounds(aabb: &Aabb, world: &GlobalTransform, min: &mut Vec3, max: &mut Vec3) {
    let affine = world.affine();
    for sx in [-1.0, 1.0] {
        for sy in [-1.0, 1.0] {
            for sz in [-1.0, 1.0] {
                let local = aabb.center + aabb.half_extents * Vec3A::new(sx, sy, sz);
                let p = Vec3::from(affine.transform_point3a(local));
                *min = min.min(p);
                *max = max.max(p);
            }
        }
    }
}

fn farthest_depth(aabb: &Aabb, world: &GlobalTransform, eye: Vec3, forward: Vec3) -> f32 {
    let affine = world.affine();
    let mut far = f32::MIN;
    for sx in [-1.0, 1.0] {
        for sy in [-1.0, 1.0] {
            for sz in [-1.0, 1.0] {
                let local = aabb.center + aabb.half_extents * Vec3A::new(sx, sy, sz);
                let p = Vec3::from(affine.transform_point3a(local));
                far = far.max((p - eye).dot(forward));
            }
        }
    }
    far
}

#[derive(SystemParam)]
struct BudgetInputs<'w> {
    limit: Res<'w, CharacterModelsLimit>,
    log: Option<Res<'w, EventLog>>,
    cutscene: Option<Res<'w, CutsceneActorState>>,
    event: Option<Res<'w, EventOtherPcHide>>,
    table: Option<Res<'w, EntityTable>>,
}

#[derive(SystemParam)]
struct BodyQueries<'w, 's> {
    parts: Query<
        'w,
        's,
        (
            Entity,
            &'static Aabb,
            &'static GlobalTransform,
            &'static InheritedVisibility,
        ),
        With<FfxiActorMeshChild>,
    >,
    parents: Query<'w, 's, &'static ChildOf>,
    owners: Query<
        'w,
        's,
        (
            &'static WorldEntity,
            Has<IsSelf>,
            Option<&'static GlobalTransform>,
        ),
    >,
    actors: Query<
        'w,
        's,
        (
            Entity,
            &'static WorldEntity,
            Has<IsSelf>,
            &'static GlobalTransform,
        ),
    >,
    roots: Query<'w, 's, &'static FfxiRenderRoot>,
    render_actors: Query<'w, 's, &'static FfxiRenderActor>,
}

fn apply_actor_draw_budget(
    inputs: BudgetInputs,
    queries: BodyQueries,
    mut order: ResMut<ActorDrawOrder>,
    mut seen_events: Local<u64>,
    mut cameras: Query<
        (Option<&Projection>, &GlobalTransform, &mut VisibleEntities),
        With<OperatorCamera>,
    >,
    marked: Query<Entity, With<BudgetCulled>>,
    in_view: Query<(), With<BodyInView>>,
    mut commands: Commands,
) {
    let BudgetInputs {
        limit,
        log,
        cutscene,
        event,
        table,
    } = inputs;
    let BodyQueries {
        parts,
        parents,
        owners,
        actors,
        roots,
        render_actors,
    } = queries;
    if let Some(log) = log.as_deref() {
        let new = log
            .pushed_total
            .saturating_sub(*seen_events)
            .min(log.recent.len() as u64);
        *seen_events = log.pushed_total;
        if log
            .recent
            .iter()
            .rev()
            .take(new as usize)
            .any(|e| matches!(e, kuluu_snapshot::ViewerEvent::ZoneChanged { .. }))
        {
            *order = ActorDrawOrder::default();
        }
    }
    let Some((projection, cam, mut view)) = cameras.iter_mut().next() else {
        return;
    };
    let eye = cam.translation();
    let forward = cam.forward().as_vec3();
    let perspective = match projection {
        Some(Projection::Perspective(p)) => Some(p),
        _ => None,
    };
    let test = ViewTest {
        eye,
        forward,
        up: cam.up().as_vec3(),
        right: cam.right().as_vec3(),
        half_tan: perspective.map(|p| (p.fov * 0.5).tan()),
        half_tan_x: perspective
            .map(|p| (p.fov * 0.5).tan() * reference_projection_aspect(p.aspect_ratio)),
    };
    let player = owners
        .iter()
        .find(|(_, is_self, _)| *is_self)
        .and_then(|(_, _, t)| t.map(GlobalTransform::translation));

    let mut bodies: HashMap<Entity, Body> = HashMap::new();
    for (part, aabb, world, inherited) in &parts {
        let Some(owner) = parents.iter_ancestors(part).find(|a| owners.contains(*a)) else {
            continue;
        };
        let body = bodies.entry(owner).or_insert(Body {
            parts: Vec::new(),
            key: f32::MIN,
            visible: false,
            min: Vec3::MAX,
            max: Vec3::MIN,
        });
        body.parts.push(part);
        body.key = body.key.max(farthest_depth(aabb, world, eye, forward));
        body.visible |= inherited.get();
        extend_bounds(aabb, world, &mut body.min, &mut body.max);
    }
    let out_of_view: HashSet<Entity> = bodies
        .iter()
        .filter(|(e, b)| {
            !test.admits(b.min, b.max) && !owners.get(**e).is_ok_and(|(_, is_self, _)| is_self)
        })
        .map(|(e, _)| *e)
        .collect();
    for (e, body) in &bodies {
        let admitted = !out_of_view.contains(e);
        if admitted == in_view.contains(*e) || (!admitted && test.behind(body.min, body.max)) {
            continue;
        }
        if admitted {
            commands.entity(*e).insert(BodyInView);
        } else {
            commands.entity(*e).remove::<BodyInView>();
        }
    }

    let table = table.as_deref();
    let always_built = table.map_or(0, |table| {
        table
            .iter()
            .filter(|record| always_has_body(record.entity.look.as_ref()))
            .count()
    });
    let mut claims = Vec::new();
    if let Some(player) = player {
        for (actor, entity, is_self, at) in &actors {
            let record = table.and_then(|table| table.get(entity.id));
            // Mounts and other props of this client have no slot in the reference's actor list.
            if entity.kind == EntityKind::Other
                || record.is_some_and(|r| always_has_body(r.entity.look.as_ref()))
            {
                continue;
            }
            let first = is_self
                || event
                    .as_deref()
                    .is_some_and(|event| event.participates(entity.id));
            if !first && record.is_some_and(|record| record.is_invisible()) {
                continue;
            }
            claims.push(BodyClaim {
                actor,
                act_index: entity.act_index,
                yalms: (at.translation() - player).with_y(0.0).length(),
                first,
            });
        }
    }
    let mut beyond = actors_without_body(always_built, claims);
    beyond.retain(|e| bodies.contains_key(e));
    for e in &beyond {
        bodies.get_mut(e).unwrap().visible = false;
    }

    let keys: HashMap<Entity, f32> = bodies.iter().map(|(e, b)| (*e, b.key)).collect();
    order.advance(&keys);
    let culled = order.walk(
        limit.0.clamp(MIN_LIMIT, MAX_LIMIT),
        |e| {
            let b = &bodies[&e];
            b.visible && !out_of_view.contains(&e)
        },
        |e| {
            let Ok((entity, is_self, _)) = owners.get(e) else {
                return false;
            };
            is_self || cutscene.as_deref().is_some_and(|c| c.is_touched(entity.id))
        },
    );

    let motionless = bodies.keys().copied().filter(|e| {
        roots
            .get(*e)
            .and_then(|root| render_actors.get(root.0))
            .is_ok_and(FfxiRenderActor::body_without_motion)
    });
    let hidden_parts: HashSet<Entity> = culled
        .iter()
        .copied()
        .chain(beyond.iter().copied())
        .chain(out_of_view.iter().copied())
        .chain(motionless)
        .flat_map(|e| bodies[&e].parts.iter().copied())
        .collect();
    if !hidden_parts.is_empty() {
        view.get_mut(TypeId::of::<Mesh3d>())
            .retain(|m| !hidden_parts.contains(m));
    }
    for e in &marked {
        if !culled.contains(&e) {
            commands.entity(e).remove::<BudgetCulled>();
        }
    }
    for e in &culled {
        if !marked.contains(*e) {
            commands.entity(*e).insert(BudgetCulled);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_snapshot::EntityKind;

    struct Scene {
        app: App,
        actors: Vec<Entity>,
        parts: Vec<Entity>,
        cam: Entity,
    }

    fn scene(count: usize) -> Scene {
        let mut app = App::new();
        app.init_resource::<CharacterModelsLimit>()
            .init_resource::<ActorDrawOrder>()
            .init_resource::<CutsceneActorState>()
            .add_systems(Update, apply_actor_draw_budget);
        let projection = Projection::Perspective(PerspectiveProjection {
            fov: 1.2,
            aspect_ratio: 1.0,
            near: 0.1,
            far: 1000.0,
            ..default()
        });
        let cam = app
            .world_mut()
            .spawn((
                OperatorCamera,
                projection,
                GlobalTransform::IDENTITY,
                VisibleEntities::default(),
            ))
            .id();
        let mut s = Scene {
            app,
            actors: Vec::new(),
            parts: Vec::new(),
            cam,
        };
        for i in 0..count {
            s.add_actor(i as u32 + 1, 5.0 + 2.0 * i as f32);
        }
        s
    }

    impl Scene {
        fn add_actor(&mut self, id: u32, depth: f32) {
            let actor = self
                .app
                .world_mut()
                .spawn(WorldEntity {
                    id,
                    act_index: id as u16,
                    kind: EntityKind::Npc,
                })
                .id();
            let part = self
                .app
                .world_mut()
                .spawn((
                    FfxiActorMeshChild,
                    Aabb::from_min_max(Vec3::new(-0.5, 0.0, -0.5), Vec3::new(0.5, 2.0, 0.5)),
                    GlobalTransform::from_translation(Vec3::new(0.0, -1.0, -depth)),
                    InheritedVisibility::VISIBLE,
                    ChildOf(actor),
                ))
                .id();
            self.actors.push(actor);
            self.parts.push(part);
        }

        fn limit(&mut self, limit: u16) {
            self.app
                .world_mut()
                .resource_mut::<CharacterModelsLimit>()
                .0 = limit;
        }

        /// One frame. Returns the indexes of bodies left out of the view.
        fn step(&mut self) -> Vec<usize> {
            let parts = self.parts.clone();
            let mut view = self
                .app
                .world_mut()
                .get_mut::<VisibleEntities>(self.cam)
                .unwrap();
            let list = view.get_mut(TypeId::of::<Mesh3d>());
            list.clear();
            list.extend(parts);
            self.app.update();
            let view = self.app.world().get::<VisibleEntities>(self.cam).unwrap();
            let shown: HashSet<Entity> = view.get(TypeId::of::<Mesh3d>()).iter().copied().collect();
            (0..self.parts.len())
                .filter(|i| !shown.contains(&self.parts[*i]))
                .collect()
        }

        fn settle(&mut self) -> Vec<usize> {
            let mut last = Vec::new();
            for _ in 0..32 {
                last = self.step();
            }
            last
        }
    }

    // A body with no motion yet draws nothing but keeps its place in the count, so the far bodies
    // the limit leaves out are the same ones it leaves out without it.
    #[test]
    fn a_body_without_motion_is_left_out_and_still_counted() {
        use crate::ffxi_actor_render::{render_actor_stub, MotionSlot};
        let mut s = scene(26);
        let mut render = render_actor_stub(1);
        render.motion_slot = MotionSlot::Empty;
        let root = s.app.world_mut().spawn(render).id();
        s.app
            .world_mut()
            .entity_mut(s.actors[0])
            .insert(FfxiRenderRoot(root));
        s.limit(25);
        assert_eq!(s.settle(), vec![0, 24, 25]);
    }

    #[test]
    fn a_body_behind_the_camera_keeps_its_view_answer() {
        let mut s = scene(1);
        let mut in_view_at = |at: Vec3| {
            s.app
                .world_mut()
                .entity_mut(s.parts[0])
                .insert(GlobalTransform::from_translation(at));
            s.step();
            s.app.world().get::<BodyInView>(s.actors[0]).is_some()
        };
        let behind = Vec3::new(0.0, -1.0, 20.0);
        assert!(!in_view_at(behind), "no answer yet");
        assert!(in_view_at(Vec3::new(0.0, -1.0, -5.0)));
        assert!(in_view_at(behind));
        assert!(!in_view_at(Vec3::new(-50.0, -1.0, -5.0)));
        assert!(!in_view_at(behind));
    }

    #[test]
    fn farthest_counted_bodies_beyond_the_limit_are_culled() {
        let mut s = scene(32);
        s.limit(30);
        assert!(s.step().is_empty());
        assert_eq!(s.settle(), vec![29, 30, 31]);
    }

    #[test]
    fn default_limit_culls_nothing_and_a_change_applies_next_frame() {
        let mut s = scene(32);
        assert!(s.settle().is_empty());
        s.limit(25);
        assert_eq!(s.step(), (24..32).collect::<Vec<_>>());
        s.limit(50);
        assert!(s.step().is_empty());
    }

    #[test]
    fn still_scene_repeats_the_same_culled_set() {
        let mut s = scene(32);
        s.limit(30);
        let first = s.settle();
        for _ in 0..10 {
            assert_eq!(s.step(), first);
        }
    }

    #[test]
    fn self_and_event_actors_keep_a_position_and_are_never_culled() {
        let mut s = scene(32);
        s.settle();
        s.limit(25);
        s.app.world_mut().entity_mut(s.actors[31]).insert(IsSelf);
        s.app
            .world_mut()
            .resource_mut::<CutsceneActorState>()
            .touch(31);
        assert_eq!(s.settle(), (24..30).collect::<Vec<_>>());
    }

    #[test]
    fn unrendered_body_draws_once_even_over_the_limit() {
        let mut s = scene(30);
        s.limit(25);
        s.settle();
        s.add_actor(99, 500.0);
        assert!(!s.step().contains(&30));
        assert!(s.step().contains(&30));
    }

    #[test]
    fn behind_camera_hidden_and_above_view_bodies_take_no_position() {
        let mut s = scene(30);
        s.limit(25);
        s.settle();
        let world = s.app.world_mut();
        world
            .entity_mut(s.parts[0])
            .insert(GlobalTransform::from_translation(Vec3::new(0.0, 0.0, 10.0)));
        world
            .entity_mut(s.parts[1])
            .insert(InheritedVisibility::HIDDEN);
        world
            .entity_mut(s.parts[2])
            .insert(GlobalTransform::from_translation(Vec3::new(
                0.0, 900.0, -20.0,
            )));
        assert_eq!(s.settle(), vec![0, 2, 27, 28, 29]);
    }

    #[test]
    fn body_far_to_the_right_stays_in_view_and_one_to_the_left_does_not() {
        let mut s = scene(2);
        for (i, x) in [(0, 60.0), (1, -60.0)] {
            s.app
                .world_mut()
                .entity_mut(s.parts[i])
                .insert(GlobalTransform::from_translation(Vec3::new(x, -1.0, -5.0)));
        }
        assert_eq!(s.settle(), vec![1]);
    }

    fn unit_view() -> ViewTest {
        ViewTest {
            eye: Vec3::ZERO,
            forward: Vec3::NEG_Z,
            up: Vec3::Y,
            right: Vec3::X,
            half_tan: Some(1.0),
            half_tan_x: Some(1.0),
        }
    }

    #[test]
    fn top_and_bottom_planes_keep_the_margin() {
        let test = unit_view();
        let at = |y: f32| {
            let c = Vec3::new(0.0, y, -10.0);
            test.admits(c - Vec3::splat(0.5), c + Vec3::splat(0.5))
        };
        let top = 10.0 + ACTOR_TOP_MARGIN * 2f32.sqrt();
        let bottom = 10.0 + ACTOR_BOTTOM_MARGIN * 2f32.sqrt();
        assert!(at(top - 0.1));
        assert!(!at(top + 0.1));
        assert!(at(-(bottom - 0.1)));
        assert!(!at(-(bottom + 0.1)));
        let behind = Vec3::new(0.0, 0.0, 0.2);
        assert!(!test.admits(behind - Vec3::splat(0.1), behind + Vec3::splat(0.1)));
    }

    /// The San d'Oria holiday tree model holds two trees 24 yalms apart, so its middle can lie left of
    /// the view while one tree fills it
    /// (docs/holiday-tree-draw-paired-implement-084c-w776-20261226.json).
    #[test]
    fn a_wide_body_with_its_middle_left_of_the_view_still_draws() {
        let test = unit_view();
        let c = Vec3::new(-14.0, 0.0, -6.0);
        assert!(!test.admits(c - Vec3::splat(0.5), c + Vec3::splat(0.5)));
        let half = Vec3::new(15.5, 10.3, 5.0);
        assert!(test.admits(c - half, c + half));
    }

    #[test]
    fn a_giant_body_with_its_middle_above_the_view_still_draws() {
        let test = unit_view();
        let c = Vec3::new(0.0, 14.0, -10.0);
        assert!(!test.admits(c - Vec3::splat(0.5), c + Vec3::splat(0.5)));
        assert!(test.admits(c - Vec3::new(2.0, 8.0, 2.0), c + Vec3::new(2.0, 8.0, 2.0)));
    }

    #[test]
    fn left_plane_keeps_its_margin_and_the_right_has_none() {
        let test = unit_view();
        let at = |x: f32| {
            let c = Vec3::new(x, 0.0, -10.0);
            test.admits(c - Vec3::splat(0.5), c + Vec3::splat(0.5))
        };
        let left = 10.0 + ACTOR_LEFT_MARGIN * 2f32.sqrt();
        assert!(at(-(left - 0.1)));
        assert!(!at(-(left + 0.1)));
        assert!(at(60.0), "far right of the view");
    }

    #[test]
    fn left_plane_uses_the_reference_horizontal_extent() {
        // Lower Jeuno, focal 350 at 1280x720: called 0.80 and hidden 0.89
        // yalms outside the left plane at depth 9.3 and 14.9.
        let t = 192.0 / 350.0;
        let tx = t * reference_projection_aspect(1280.0 / 720.0);
        let test = ViewTest {
            half_tan: Some(t),
            half_tan_x: Some(tx),
            ..unit_view()
        };
        let norm = (1.0 + tx * tx).sqrt();
        for depth in [9.34, 14.92] {
            let at = |outside: f32| {
                let c = Vec3::new(-(tx * depth + outside * norm), 0.0, -depth);
                test.admits(c - Vec3::splat(0.5), c + Vec3::splat(0.5))
            };
            assert!(at(0.80), "depth {depth}");
            assert!(!at(0.89), "depth {depth}");
        }
    }

    #[test]
    fn one_bubble_pass_sends_a_far_body_back_and_a_near_one_up_one_place() {
        let mut world = World::new();
        let ids: Vec<Entity> = (0..4).map(|_| world.spawn_empty().id()).collect();
        let mut keys: HashMap<Entity, f32> =
            ids.iter().copied().zip([1.0, 2.0, 3.0, 4.0]).collect();
        let mut order = ActorDrawOrder::default();
        for _ in 0..4 {
            order.advance(&keys);
        }
        assert_eq!(order.order, ids);
        keys.insert(ids[0], 9.0);
        keys.insert(ids[3], 0.5);
        order.advance(&keys);
        assert_eq!(order.order, vec![ids[1], ids[2], ids[3], ids[0]]);
    }

    #[test]
    fn new_actor_enters_at_the_head_then_sorts_by_one_pass() {
        let mut world = World::new();
        let ids: Vec<Entity> = (0..3).map(|_| world.spawn_empty().id()).collect();
        let mut keys: HashMap<Entity, f32> = HashMap::from([(ids[0], 1.0), (ids[1], 2.0)]);
        let mut order = ActorDrawOrder::default();
        order.advance(&keys);
        keys.insert(ids[2], 1.5);
        order.advance(&keys);
        // Head entry 2 (key 1.5) is passed once by the pass and stops behind key 1.0.
        assert_eq!(order.order, vec![ids[0], ids[2], ids[1]]);
    }

    #[test]
    fn culling_marks_the_actor_and_leaves_its_transform() {
        let mut s = scene(30);
        s.limit(25);
        s.app
            .world_mut()
            .entity_mut(s.actors[29])
            .insert(Transform::from_xyz(1.0, 2.0, 3.0));
        s.settle();
        let w = s.app.world();
        assert!(w.get::<BudgetCulled>(s.actors[29]).is_some());
        assert!(w.get::<BudgetCulled>(s.actors[0]).is_none());
        assert_eq!(
            w.get::<Transform>(s.actors[29]).unwrap().translation,
            Vec3::new(1.0, 2.0, 3.0)
        );
    }

    /// Stands the local player at the origin with `near` other NPCs 10 yalms away.
    fn crowd(s: &mut Scene, near: u16) {
        let world = s.app.world_mut();
        world.spawn((
            WorldEntity {
                id: 900,
                act_index: 900,
                kind: EntityKind::Pc,
            },
            IsSelf,
            GlobalTransform::IDENTITY,
        ));
        for i in 0..near {
            world.spawn((
                WorldEntity {
                    id: 1000 + u32::from(i),
                    act_index: 1000 + i,
                    kind: EntityKind::Npc,
                },
                GlobalTransform::from_translation(Vec3::new(10.0, 0.0, 0.0)),
            ));
        }
    }

    fn stand_at(s: &mut Scene, actor: usize, yalms: f32) {
        s.app
            .world_mut()
            .entity_mut(s.actors[actor])
            .insert(GlobalTransform::from_translation(Vec3::new(
                0.0, 0.0, -yalms,
            )));
    }

    /// Bodies that the reference held at one pose in Northern San d'Oria while NPCs were added near
    /// the player, and in Lower Jeuno
    /// (docs/actor-body-limit-paired-implement-084c-w776-20261226.json). `near` counts the actors
    /// closer than the listed ones, `doors` the doors and lifts. Rows are slot index, yalms, body.
    #[test]
    fn the_nearest_fifty_actors_have_a_body_at_any_distance() {
        struct Reading {
            near: usize,
            doors: usize,
            far: &'static [(u16, f32, bool)],
        }
        let readings = [
            Reading {
                near: 12,
                doors: 1,
                far: &[
                    (1793, 40.0, true),
                    (1794, 40.0, true),
                    (1792, 40.1, true),
                    (1795, 40.1, true),
                    (6, 43.6, true),
                    (69, 43.8, true),
                    (113, 44.7, true),
                    (70, 46.3, true),
                    (9, 48.9, true),
                ],
            },
            Reading {
                near: 40,
                doors: 1,
                far: &[
                    (5, 38.3, true),
                    (101, 39.9, true),
                    (1793, 40.0, true),
                    (1794, 40.0, true),
                    (1792, 40.1, true),
                    (1795, 40.1, true),
                    (6, 43.6, false),
                    (69, 43.8, true),
                    (113, 44.7, true),
                    (70, 46.3, true),
                    (9, 48.9, false),
                ],
            },
            Reading {
                near: 49,
                doors: 1,
                far: &[(121, 29.2, false), (103, 32.1, false), (1793, 40.0, false)],
            },
            Reading {
                near: 32,
                doors: 17,
                far: &[
                    (20, 35.4, true),
                    (50, 36.4, false),
                    (71, 37.6, false),
                    (62, 48.4, false),
                ],
            },
        ];
        for (index, reading) in readings.iter().enumerate() {
            let mut world = World::new();
            let mut claim = |act_index, yalms| BodyClaim {
                actor: world.spawn_empty().id(),
                act_index,
                yalms,
                first: false,
            };
            let mut claims: Vec<BodyClaim> = (0..reading.near)
                .map(|i| claim(2000 + i as u16, 10.0))
                .collect();
            let far: Vec<BodyClaim> = reading
                .far
                .iter()
                .map(|&(act_index, yalms, _)| claim(act_index, yalms))
                .collect();
            claims.extend(&far);
            let without = actors_without_body(reading.doors, claims);
            for (claim, &(act_index, yalms, body)) in far.iter().zip(reading.far) {
                assert_eq!(
                    !without.contains(&claim.actor),
                    body,
                    "reading {index}, slot {act_index} at {yalms} yalms"
                );
            }
        }
    }

    #[test]
    fn a_far_actor_loses_its_body_only_when_the_list_is_full() {
        let mut s = scene(1);
        stand_at(&mut s, 0, 48.0);
        crowd(&mut s, 48);
        assert!(s.settle().is_empty(), "the fiftieth actor has a body");
        s.app.world_mut().spawn((
            WorldEntity {
                id: 800,
                act_index: 800,
                kind: EntityKind::Pc,
            },
            GlobalTransform::from_translation(Vec3::new(5.0, 0.0, 0.0)),
        ));
        assert_eq!(s.settle(), vec![0], "a nearer player takes the last place");
    }

    #[test]
    fn an_actor_without_a_body_takes_no_budget_position() {
        let mut s = scene(30);
        s.limit(25);
        for i in 0..30 {
            stand_at(&mut s, i, if i == 1 { 36.0 } else { 5.0 });
        }
        crowd(&mut s, 20);
        let left_out = s.settle();
        assert!(left_out.contains(&1), "the farthest of 51 actors");
        // 29 counted bodies at limit 25: the budget still culls its own share.
        assert_eq!(left_out.len(), 1 + 29 - 24);
    }

    /// Monarch Linn event 15 shows its actors in scene map 640, about 450 yalms
    /// from the player's zone position.
    #[test]
    fn an_event_participant_keeps_its_body_when_the_list_is_full() {
        let mut s = scene(1);
        stand_at(&mut s, 0, 450.0);
        crowd(&mut s, 60);
        assert_eq!(s.settle(), vec![0]);
        let id = s.app.world().get::<WorldEntity>(s.actors[0]).unwrap().id;
        s.app
            .insert_resource(EventOtherPcHide::with_mode(0).with_participant(id));
        assert!(s.settle().is_empty());
        s.app.insert_resource(EventOtherPcHide::with_mode(0));
        assert_eq!(s.settle(), vec![0]);
    }

    #[test]
    fn a_body_place_goes_by_ground_distance() {
        let mut s = scene(1);
        s.app
            .world_mut()
            .entity_mut(s.actors[0])
            .insert(GlobalTransform::from_translation(Vec3::new(
                0.0, -30.0, -9.0,
            )));
        crowd(&mut s, 60);
        assert!(s.settle().is_empty(), "9 yalms flat, 31 straight");
    }
}
