//! Config > Misc. Character Models Displayed: caps how many actor bodies the
//! view submits per frame.
//!
//! Counted actors are ranked near to far with one bubble-sort pass per frame,
//! so a still scene settles on a stable order. The farthest counted bodies
//! beyond the limit are left out of the camera's mesh list. Only the body
//! meshes are filtered. Entity Transforms, name plates and shadow casters keep
//! their own owners.
//!
//! Distance from the player removes no body here. The reference's limit on the
//! number of actors is the optional `actor_limit` plugin, which is off
//! in the baseline.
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
use crate::ffxi_actor_render::{FfxiActorMeshChild, FfxiRenderActor, FfxiRenderRoot};
use kuluu_render_core::components::{IsSelf, WorldEntity};
use kuluu_render_core::snapshot::EventLog;
use kuluu_render_core::view_camera::{reference_projection_aspect, OperatorCamera};

/// Slider range of the Config > Misc. field.
pub const MIN_LIMIT: u16 = 25;
pub const MAX_LIMIT: u16 = 50;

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
    owners: Query<'w, 's, (&'static WorldEntity, Has<IsSelf>)>,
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
    } = inputs;
    let BodyQueries {
        parts,
        parents,
        owners,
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
            !test.admits(b.min, b.max) && !owners.get(**e).is_ok_and(|(_, is_self)| is_self)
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

    let keys: HashMap<Entity, f32> = bodies.iter().map(|(e, b)| (*e, b.key)).collect();
    order.advance(&keys);
    let culled = order.walk(
        limit.0.clamp(MIN_LIMIT, MAX_LIMIT),
        |e| {
            let b = &bodies[&e];
            b.visible && !out_of_view.contains(&e)
        },
        |e| {
            let Ok((entity, is_self)) = owners.get(e) else {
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

    #[test]
    fn a_distant_npc_keeps_its_body() {
        let mut s = scene(1);
        s.app.world_mut().spawn((
            WorldEntity {
                id: 900,
                act_index: 900,
                kind: EntityKind::Pc,
            },
            IsSelf,
            GlobalTransform::IDENTITY,
        ));
        s.app
            .world_mut()
            .entity_mut(s.actors[0])
            .insert(GlobalTransform::from_translation(Vec3::new(
                0.0, 0.0, -450.0,
            )));
        assert!(s.settle().is_empty());
    }
}
