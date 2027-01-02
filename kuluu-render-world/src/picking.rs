use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::picking::backend::{ray::RayMap, HitData, PointerHits};
use bevy::picking::hover::HoverMap;
use bevy::picking::mesh_picking::MeshPickingPlugin;
use bevy::picking::pointer::{PointerButton, PointerId};
use bevy::picking::prelude::*;
use bevy::picking::Pickable;
use bevy::prelude::*;
use kuluu_snapshot::EntityKind;

use crate::camera::CameraMode;
use kuluu_render_actors::drawn_targets::DrawnTargets;
use kuluu_render_actors::scene::{BakedActor, Target};
use kuluu_render_core::components::{IsSelf, Nameplate, WorldEntity};
use kuluu_render_core::target_request::{TargetAssign, TargetAssignSet, TargetAssigner};
use kuluu_render_ui::input_mode::InputMode;

pub use kuluu_render_actors::scene::HitboxAssets;

pub use kuluu_render_core::pointer_state::{HoveredEntity, PickBridgePointer};

pub struct PickingPlugin;

/// Gate for world-click targeting. When false, `click_to_target_system`
/// ignores pointer clicks so UI clicks outside the game world (launcher /
/// character-select buttons) can't leak into world targeting and spuriously
/// open the Commands list. Defaults true for the launcher-less wasm
/// viewer; the native client toggles it per `AppPhase::InGame`.
#[derive(Resource, Debug, Clone, Copy)]
pub struct WorldPickingEnabled(pub bool);

impl Default for WorldPickingEnabled {
    fn default() -> Self {
        Self(true)
    }
}

impl Plugin for PickingPlugin {
    fn build(&self, app: &mut App) {
        // Opt-in picking: only entities with a Pickable marker are hit
        // candidates (entity roots + hitbox cuboids). Without this, Bevy's
        // default require_markers=false treats every visible Mesh3d — MZB zone
        // floor, MMB props, water, skinned actor bodies — as a blocking hit, so
        // nearer geometry swallows the ray and entity hitboxes never receive
        // Over/Click (kuluu-k929). Inserted after the plugin so it wins over the
        // plugin's init_resource; the OperatorCamera carries MeshPickingCamera
        // (camera.rs), mandatory once markers are required
        // (bevy_picking mesh_picking/mod.rs early-returns for unmarked cameras).
        app.add_plugins(MeshPickingPlugin)
            .insert_resource(bevy::picking::mesh_picking::MeshPickingSettings {
                require_markers: true,
                ..default()
            })
            .init_resource::<HoveredEntity>()
            .init_resource::<CameraMode>()
            .init_resource::<PickBridgePointer>()
            .init_resource::<WorldPickingEnabled>()
            .add_systems(
                PreUpdate,
                pick_nameplates.in_set(bevy::picking::PickingSystems::Backend),
            )
            .add_systems(
                Update,
                (
                    (click_to_target_system, right_release_clears_target_system)
                        .before(TargetAssignSet),
                    update_hovered_entity_system.in_set(kuluu_render_core::schedule_sets::PointerSet::Hover),
                    sync_entity_hitboxes
                        .after(kuluu_render_actors::npc_presentation_motion::NpcPresentationMotionSet::Apply)
                        .run_if(resource_exists::<HitboxAssets>),
                ),
            );
    }
}

const NAMEPLATE_QUAD_HALF_EXTENT: f32 = 0.5;

fn nameplate_hit_distance(ray: Ray3d, transform: &GlobalTransform) -> Option<f32> {
    let inverse = transform.affine().inverse();
    let origin = inverse.transform_point3(ray.origin);
    let direction = inverse.transform_vector3(*ray.direction);
    if direction.z.abs() <= f32::EPSILON {
        return None;
    }
    let distance = -origin.z / direction.z;
    let point = origin + distance * direction;
    (distance >= 0.0
        && point.x.abs() <= NAMEPLATE_QUAD_HALF_EXTENT
        && point.y.abs() <= NAMEPLATE_QUAD_HALF_EXTENT)
        .then_some(distance)
}

/// The final pass draws plates outside the operator camera's render layers.
fn pick_nameplates(
    rays: Res<RayMap>,
    cameras: Query<&Camera, With<crate::camera::OperatorCamera>>,
    plates: Query<(Entity, &GlobalTransform, &Visibility, &Pickable), With<Nameplate>>,
    mut hits: MessageWriter<PointerHits>,
) {
    for (id, ray) in rays.iter() {
        let Ok(camera) = cameras.get(id.camera) else {
            continue;
        };
        let picks = plates
            .iter()
            .filter(|(_, _, visibility, pickable)| {
                !matches!(visibility, Visibility::Hidden) && pickable.is_hoverable
            })
            .filter_map(|(entity, transform, _, _)| {
                let distance = nameplate_hit_distance(*ray, transform)?;
                Some((
                    entity,
                    HitData::new(id.camera, distance, Some(ray.get_point(distance)), None),
                ))
            })
            .collect::<Vec<_>>();
        if !picks.is_empty() {
            hits.write(PointerHits::new(id.pointer, picks, camera.order as f32));
        }
    }
}

#[derive(Component)]
pub struct EntityHitbox {
    pub entity_id: u32,
}

#[derive(Component)]
struct HitboxChild(Entity);

fn fallback_hitbox_height(kind: EntityKind) -> f32 {
    match kind {
        EntityKind::Pet => 1.2,
        EntityKind::Mob => 2.0,
        _ => 2.2,
    }
}

const HITBOX_VERTICAL_PAD: f32 = 0.2;

fn hitbox_dims(kind: EntityKind, baked: Option<&BakedActor>) -> (f32, f32, f32) {
    let model_height = baked
        .map(|b| b.actor_height)
        .unwrap_or_else(|| fallback_hitbox_height(kind))
        .max(0.3);
    let half_width = (model_height * 0.35).clamp(0.6, 1.7);
    let box_height = model_height + 2.0 * HITBOX_VERTICAL_PAD;
    let center_y = model_height * 0.5;
    (half_width, box_height, center_y)
}

/// The self hitbox reports its hits without blocking the ray: the box is
/// deliberately oversized, so a target in front of, inside, or behind it must
/// still reach the hover map and outrank self via [`choose_hovered_id`].
const SELF_PICKABLE: Pickable = Pickable {
    should_block_lower: false,
    is_hoverable: true,
};

/// Retail selects your own character on a click like any other actor. The
/// first-person eye sits inside the hitbox, where the box would swallow every
/// world click, so the self box is a click surface in chase view only.
pub fn self_hitbox_pickable(mode: CameraMode) -> Pickable {
    if matches!(mode, CameraMode::Chase) {
        SELF_PICKABLE
    } else {
        Pickable::IGNORE
    }
}

fn sync_entity_hitboxes(
    mut commands: Commands,
    assets: Res<HitboxAssets>,
    camera_mode: Res<CameraMode>,
    q_entity: Query<
        (
            Entity,
            &WorldEntity,
            Option<&BakedActor>,
            Option<&HitboxChild>,
            &Transform,
            Option<&kuluu_render_core::components::ActorVisualPosition>,
            Has<IsSelf>,
        ),
        Without<EntityHitbox>,
    >,
    mut q_box: Query<(&mut Transform, &mut Pickable), With<EntityHitbox>>,
    mut q_root_pick: Query<&mut Pickable, (With<WorldEntity>, Without<EntityHitbox>)>,
) {
    for (parent_e, world, baked, child, parent, visual, is_self) in &q_entity {
        let (half_width, box_height, center_y) = hitbox_dims(world.kind, baked);
        let translation = Vec3::new(0.0, center_y, 0.0)
            + visual.map_or(Vec3::ZERO, |position| position.local_offset(parent));
        let scale = Vec3::new(half_width * 2.0, box_height, half_width * 2.0);
        let pickable = if is_self {
            self_hitbox_pickable(*camera_mode)
        } else {
            Pickable::default()
        };
        // The placeholder ball rides the entity root with a blocking Pickable;
        // self's root gets the same non-blocking surface as its hitbox so a
        // target behind the player is reachable through it too.
        if is_self {
            if let Ok(mut root_pick) = q_root_pick.get_mut(parent_e) {
                if *root_pick != pickable {
                    *root_pick = pickable;
                }
            }
        }

        match child {
            Some(HitboxChild(box_e)) => {
                if let Ok((mut tf, mut pick)) = q_box.get_mut(*box_e) {
                    if tf.scale != scale || tf.translation != translation {
                        tf.translation = translation;
                        tf.scale = scale;
                    }
                    if *pick != pickable {
                        *pick = pickable;
                    }
                }
            }
            None => {
                let box_e = commands
                    .spawn((
                        EntityHitbox {
                            entity_id: world.id,
                        },
                        Mesh3d(assets.mesh.clone()),
                        MeshMaterial3d(assets.material.clone()),
                        Transform {
                            translation,
                            scale,
                            ..default()
                        },
                        Visibility::Visible,
                        NotShadowCaster,
                        NotShadowReceiver,
                        pickable,
                        ChildOf(parent_e),
                    ))
                    .id();
                commands.entity(parent_e).insert(HitboxChild(box_e));
            }
        }
    }
}

pub fn update_hovered_entity_system(
    hover_map: Res<HoverMap>,
    bridge: Res<PickBridgePointer>,
    scene: Res<kuluu_render_core::snapshot::SceneState>,
    world_q: Query<&WorldEntity>,
    parent_q: Query<&ChildOf>,
    nameplate_q: Query<&Nameplate>,
    mut hovered: ResMut<HoveredEntity>,
) {
    let id = priority_hover_id(
        &hover_map,
        &bridge,
        &world_q,
        &parent_q,
        &nameplate_q,
        &scene,
    );
    if hovered.id != id {
        hovered.id = id;
    }
}

/// The self hitbox reports without blocking, so several entities can sit under
/// one pointer; gather every resolved (id, depth) and let [`choose_hovered_id`]
/// rank them. Hits from the mouse and the render-scale bridge pointer count
/// alike; id 0 is the self entity before its char id arrives.
/// Untargetable entities (invisible "[obj]" event points, hidden NPCs) do not
/// hover: the mouse behaves exactly like the click path, which already refuses
/// to select them — no hover card, no cursor swap, and they do not mask a real
/// entity behind them. Unknown ids (snapshot mid-sync) stay hoverable. Doors
/// pass: is_targetable carves them out for the retail Talk flow.
fn priority_hover_id(
    hover_map: &HoverMap,
    bridge: &PickBridgePointer,
    world_q: &Query<&WorldEntity>,
    parent_q: &Query<&ChildOf>,
    nameplate_q: &Query<&Nameplate>,
    scene: &kuluu_render_core::snapshot::SceneState,
) -> Option<u32> {
    let snap = &scene.snapshot;
    let hits = [Some(PointerId::Mouse), bridge.0]
        .into_iter()
        .flatten()
        .filter_map(|pointer| hover_map.get(&pointer))
        .flatten()
        .filter_map(|(entity, hit)| {
            let id = resolve_hit_entity_id(*entity, world_q, parent_q, nameplate_q)?;
            (id != 0).then_some((id, hit.depth))
        })
        .filter(|(id, _)| {
            snap.entities
                .iter()
                .find(|e| e.id == *id)
                .map(|e| e.is_targetable() && !scene.cursor_ignores.passes_over(e, snap))
                .unwrap_or(true)
        });
    choose_hovered_id(hits, snap.self_char_id)
}

/// Any non-self hit outranks self at any depth — the self box is oversized on
/// purpose, so a target in front of, inside, or behind it always wins; nearest
/// depth decides between non-self hits. Self is picked only when it is the
/// sole entity under the pointer.
fn choose_hovered_id(
    hits: impl IntoIterator<Item = (u32, f32)>,
    self_id: Option<u32>,
) -> Option<u32> {
    let mut nearest_other: Option<(u32, f32)> = None;
    let mut self_hit = false;
    for (id, depth) in hits {
        if Some(id) == self_id {
            self_hit = true;
        } else if nearest_other.is_none_or(|(_, d)| depth < d) {
            nearest_other = Some((id, depth));
        }
    }
    nearest_other
        .map(|(id, _)| id)
        .or(if self_hit { self_id } else { None })
}

fn find_world_entity<'q>(
    mut entity: Entity,
    world_q: &'q Query<&WorldEntity>,
    parent_q: &Query<&ChildOf>,
) -> Option<&'q WorldEntity> {
    for _ in 0..8 {
        if let Ok(w) = world_q.get(entity) {
            return Some(w);
        }
        match parent_q.get(entity) {
            Ok(parent) => entity = parent.0,
            Err(_) => return None,
        }
    }
    None
}

fn resolve_hit_entity_id(
    hit: Entity,
    world_q: &Query<&WorldEntity>,
    parent_q: &Query<&ChildOf>,
    nameplate_q: &Query<&Nameplate>,
) -> Option<u32> {
    if let Some(w) = find_world_entity(hit, world_q, parent_q) {
        // A mount is scenery on its rider; a hit on it selects the rider.
        return Some(kuluu_render_actors::scene::mount_actor_rider(w.id).unwrap_or(w.id));
    }
    nameplate_q.get(hit).ok().map(|np| np.entity_id)
}

pub fn resolve_click_target(
    hit_id: Option<u32>,
    current_target: Option<u32>,
    locked: bool,
) -> ClickResolution {
    let resolution = match hit_id {
        Some(0) => match current_target {
            Some(_) => ClickResolution::Clear,
            None => ClickResolution::OpenContextMenu,
        },

        Some(id) if Some(id) == current_target => ClickResolution::OpenContextMenu,

        Some(id) => ClickResolution::Set(id),

        None => match current_target {
            Some(_) => ClickResolution::Clear,
            None => ClickResolution::OpenContextMenu,
        },
    };
    match resolution {
        // Clicking the locked target still opens its menu — that is not a
        // de-select, and it is the mouse route to Switch Target/Disengage.
        ClickResolution::Set(_) | ClickResolution::Clear if locked => ClickResolution::Ignored,
        other => other,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClickResolution {
    Set(u32),

    Clear,

    OpenContextMenu,

    Ignored,
}

/// The reference drops the selected target when the right button comes up over the world, after a
/// camera drag and after a plain click alike; the Target bar stays while the button is held
/// (kuluu-next-lg9.11). A click made while a menu is open cancels that menu instead. An engage lock
/// keeps its target, and so does a gesture that focus loss cancels (the pointer is reset).
pub fn right_release_clears_target_system(
    pointer: Res<crate::mouse::MousePointer>,
    input_mode: Res<InputMode>,
    target: Res<Target>,
    mut assigner: TargetAssigner,
    mut was_dragging: Local<bool>,
    mut was_world: Local<bool>,
) {
    let dragging = pointer.right && pointer.right_dragged;
    let world = matches!(*input_mode, InputMode::World);
    let drag_released = std::mem::replace(&mut *was_dragging, dragging)
        && !dragging
        && !pointer.right
        && pointer.cursor_pos.is_some()
        && world;
    let clicked = pointer.right_clicked && world && std::mem::replace(&mut *was_world, world);
    *was_world = world;
    if !(drag_released || clicked) || target.id.is_none() {
        return;
    }
    assigner.assign(TargetAssign::silent(None).with_engage_lock());
}

/// Self identity comes from the table's self slot, not a per-entity
/// comparison against a snapshot field.
pub fn click_to_target_system(
    mut clicks: MessageReader<PointerClick>,
    q_world: Query<&WorldEntity>,
    q_parent: Query<&ChildOf>,
    q_nameplate: Query<&Nameplate>,
    pointer: Res<crate::mouse::MousePointer>,
    scene: Res<kuluu_render_core::snapshot::SceneState>,
    enabled: Res<WorldPickingEnabled>,
    lock_on: Res<kuluu_render_core::lock_on::LockOn>,
    fishing_spot: Res<crate::fishing_spot::FishingSpot>,
    hover_map: Res<HoverMap>,
    bridge: Res<PickBridgePointer>,
    ui_nodes: Query<(), With<bevy::ui::ComputedNode>>,
    drawn: DrawnTargets,
    target: Res<Target>,
    mut assigner: TargetAssigner,
    mut input_mode: ResMut<InputMode>,
) {
    if !enabled.0 {
        clicks.clear();
        return;
    }
    let winner = priority_hover_id(
        &hover_map,
        &bridge,
        &q_world,
        &q_parent,
        &q_nameplate,
        &scene,
    );
    // One physical click emits one Click per hovered entity — the priority
    // winner's surface, self's non-blocking box beside it, and the full-window
    // surface under everything that resolves to no entity (and is what makes
    // click-on-empty-ground reach us at all). Resolve the click exactly once:
    // the winner's world hit if present, else the background passthrough.
    let mut world_hit: Option<u32> = None;
    let mut background_hit = false;
    for ev in clicks.read() {
        if ev.button != PointerButton::Primary {
            continue;
        }
        if !matches!(*input_mode, InputMode::World) {
            continue;
        }

        if pointer.left_dragged || pointer.left_released_after_drag {
            continue;
        }
        // A click on a HUD node belongs to that node, not to the ground.
        if ui_nodes.contains(ev.entity) {
            continue;
        }
        match resolve_hit_entity_id(ev.entity, &q_world, &q_parent, &q_nameplate) {
            Some(id) if winner == Some(id) => world_hit = Some(id),
            Some(_) => {}
            None => background_hit = true,
        }
    }
    let hit_id = match (world_hit, background_hit) {
        (Some(id), _) => Some(id),
        (None, true) => None,
        (None, false) => return,
    };
    if let Some(id) = hit_id {
        if id != 0
            && scene.snapshot.entities.iter().any(|e| {
                e.id == id
                    && (!e.is_targetable() || scene.cursor_ignores.passes_over(e, &scene.snapshot))
            })
        {
            return;
        }
    }
    let engaged = matches!(
        scene.snapshot.current_goal,
        Some(kuluu_snapshot::ReactorGoal::Engaged { .. })
    );
    let has_target = kuluu_render_core::lock_on::has_main_target(&scene.snapshot, target.id);
    let locked = kuluu_render_core::lock_on::suppresses_retarget(engaged, has_target, &lock_on);
    match resolve_click_target(hit_id, target.id, locked) {
        ClickResolution::Ignored => {}
        ClickResolution::Set(id) => {
            assigner.assign(TargetAssign::silent(Some(id)).with_engage_lock());
        }
        ClickResolution::Clear => {
            assigner.assign(TargetAssign::silent(None).with_engage_lock());
        }
        ClickResolution::OpenContextMenu => {
            use kuluu_render_ui::commands_context::CommandsContext;
            let engaged = matches!(
                scene.snapshot.current_goal,
                Some(kuluu_snapshot::ReactorGoal::Engaged { .. })
            );
            let context = CommandsContext::observe(
                &scene.snapshot,
                target.id,
                engaged,
                fishing_spot.0.is_ready(),
            );
            // The Commands session closes a list that has no rows.
            if let Some(context) = context {
                let context = context.seen_from(&scene.snapshot, |entity| drawn.draws(entity));
                *input_mode =
                    InputMode::Menu(kuluu_render_ui::input_mode::MenuStack::commands(context));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use bevy::camera::NormalizedRenderTarget;
    use bevy::ecs::system::RunSystemOnce;
    use bevy::picking::pointer::Location;

    #[test]
    fn a_right_release_over_the_world_clears_the_target() {
        use crate::mouse::MousePointer;
        let mut app = App::new();
        app.insert_resource(MousePointer {
            cursor_pos: Some(Vec2::ZERO),
            ..default()
        })
        .init_resource::<InputMode>()
        .init_resource::<kuluu_render_core::snapshot::SceneState>()
        .init_resource::<kuluu_render_core::lock_on::LockOn>()
        .insert_resource(Target { id: Some(9) })
        .add_systems(
            Update,
            right_release_clears_target_system.before(TargetAssignSet),
        )
        .add_plugins(crate::target_apply::TargetAssignPlugin);
        let set = |app: &mut App, held: bool, dragged: bool, clicked: bool| {
            let mut pointer = app.world_mut().resource_mut::<MousePointer>();
            (pointer.right, pointer.right_dragged, pointer.right_clicked) =
                (held, dragged, clicked);
            app.update();
            app.world().resource::<Target>().id
        };
        assert_eq!(set(&mut app, true, false, false), Some(9), "press keeps it");
        assert_eq!(set(&mut app, true, true, false), Some(9), "drag keeps it");
        assert_eq!(set(&mut app, false, false, false), None, "release clears");
        app.world_mut().resource_mut::<Target>().id = Some(4);
        assert_eq!(set(&mut app, false, false, true), None, "click clears");

        app.world_mut().resource_mut::<Target>().id = Some(5);
        set(&mut app, true, true, false);
        app.world_mut().resource_mut::<MousePointer>().cursor_pos = None;
        assert_eq!(set(&mut app, false, false, false), Some(5), "focus loss");

        app.world_mut().resource_mut::<MousePointer>().cursor_pos = Some(Vec2::ZERO);
        *app.world_mut().resource_mut::<InputMode>() = InputMode::Trade;
        set(&mut app, true, true, false);
        assert_eq!(
            set(&mut app, false, false, false),
            Some(5),
            "a drag outside the world"
        );

        *app.world_mut().resource_mut::<InputMode>() = InputMode::World;
        app.world_mut()
            .resource_mut::<kuluu_render_core::lock_on::LockOn>()
            .target_id = Some(5);
        set(&mut app, false, false, false);
        assert_eq!(
            set(&mut app, false, false, true),
            Some(5),
            "a lock keeps it"
        );
    }

    #[test]
    fn without_a_target_owner_mouse_input_leaves_the_target() {
        let mut world = click_world();
        world.remove_resource::<kuluu_render_core::target_request::TargetAssignQueue>();
        let (_root, hitbox) = spawn_hit_entity(&mut world, 7);
        set_hover(&mut world, &[(hitbox, 1.0)]);
        send_click(&mut world, hitbox);
        world.run_system_once(click_to_target_system).unwrap();
        assert_eq!(world.resource::<Target>().id, None);

        let mut app = App::new();
        app.insert_resource(crate::mouse::MousePointer {
            cursor_pos: Some(Vec2::ZERO),
            ..default()
        })
        .init_resource::<InputMode>()
        .insert_resource(Target { id: Some(9) })
        .add_systems(Update, right_release_clears_target_system);
        app.update();
        app.world_mut()
            .resource_mut::<crate::mouse::MousePointer>()
            .right_clicked = true;
        app.update();
        assert_eq!(app.world().resource::<Target>().id, Some(9));
    }

    #[test]
    fn a_hit_on_a_mount_actor_selects_its_rider() {
        const RIDER: u32 = 7;
        let mut world = World::new();
        let mount = world
            .spawn(WorldEntity {
                id: kuluu_render_actors::scene::mount_actor_id(RIDER),
                act_index: 0x400,
                kind: kuluu_snapshot::EntityKind::Pc,
            })
            .id();
        let hitbox = world.spawn(ChildOf(mount)).id();
        let resolved = world
            .run_system_once(
                move |world_q: Query<&WorldEntity>,
                      parent_q: Query<&ChildOf>,
                      nameplate_q: Query<&Nameplate>| {
                    resolve_hit_entity_id(hitbox, &world_q, &parent_q, &nameplate_q)
                },
            )
            .unwrap();
        assert_eq!(resolved, Some(RIDER));
        assert_eq!(choose_hovered_id([(RIDER, 1.0)], Some(RIDER)), Some(RIDER));
    }

    #[test]
    fn nameplate_ray_uses_transformed_quad_bounds_and_world_distance() {
        let transform = GlobalTransform::from(
            Transform::from_xyz(3.0, 4.0, -8.0).with_scale(Vec3::new(4.0, 2.0, 1.0)),
        );
        let ray = Ray3d::new(Vec3::new(4.5, 4.5, 0.0), Dir3::NEG_Z);
        assert_eq!(nameplate_hit_distance(ray, &transform), Some(8.0));
        let miss = Ray3d::new(Vec3::new(5.1, 4.0, 0.0), Dir3::NEG_Z);
        assert_eq!(nameplate_hit_distance(miss, &transform), None);
        assert_eq!(
            nameplate_hit_distance(Ray3d::new(ray.origin, Dir3::Z), &transform),
            None
        );
    }

    #[test]
    fn backend_picks_visible_nameplate_without_body_or_plate_camera_layer() {
        use bevy::camera::visibility::RenderLayers;
        use bevy::picking::backend::ray::RayId;
        let mut world = World::new();
        world.init_resource::<Messages<PointerHits>>();
        let camera = world
            .spawn((
                Camera::default(),
                crate::camera::OperatorCamera,
                RenderLayers::layer(0),
            ))
            .id();
        let mut rays = RayMap::default();
        rays.map.insert(
            RayId::new(camera, PointerId::Mouse),
            Ray3d::new(Vec3::ZERO, Dir3::NEG_Z),
        );
        world.insert_resource(rays);
        let plate = world
            .spawn((
                Nameplate {
                    entity_id: 42,
                    kind: EntityKind::Npc,
                },
                kuluu_render_core::nameplate_overlay::nameplate_render_layers(),
                GlobalTransform::from_translation(Vec3::new(0.0, 0.0, -5.0)),
                Visibility::Visible,
                Pickable::default(),
            ))
            .id();
        world.run_system_once(pick_nameplates).unwrap();
        let events: Vec<_> = world
            .resource_mut::<Messages<PointerHits>>()
            .drain()
            .collect();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].picks[0].0, plate);
        assert_eq!(events[0].picks[0].1.depth, 5.0);
        world.entity_mut(plate).insert(Visibility::Hidden);
        world.run_system_once(pick_nameplates).unwrap();
        assert!(world
            .resource_mut::<Messages<PointerHits>>()
            .drain()
            .next()
            .is_none());
    }

    /// click_to_target_system reads self from the table, so it is stamped to
    /// match the snapshot's self_char_id.
    fn click_world() -> World {
        let mut world = World::new();
        world.insert_resource(Messages::<PointerClick>::default());
        world.insert_resource(crate::mouse::MousePointer::default());
        let mut scene = kuluu_render_core::snapshot::SceneState::default();
        scene.snapshot.self_char_id = Some(7);
        // Commands opens only for a player in a zone.
        scene.snapshot.stage = kuluu_snapshot::Stage::InZone;
        world.insert_resource(scene);
        let mut table = kuluu_render_core::entity_table::EntityTable::default();
        table.set_self_id(Some(7));
        world.insert_resource(table);
        world.insert_resource(WorldPickingEnabled(true));
        world.insert_resource(kuluu_render_core::lock_on::LockOn::default());
        world.insert_resource(crate::fishing_spot::FishingSpot::default());
        world.insert_resource(HoverMap::default());
        world.insert_resource(PickBridgePointer::default());
        world.insert_resource(Target::default());
        world.init_resource::<kuluu_render_core::target_request::TargetAssignQueue>();
        world.insert_resource(InputMode::default());
        world
    }

    /// The click system with the target owner's apply step after it.
    fn run_click(world: &mut World) {
        world.run_system_once(click_to_target_system).unwrap();
        let mut owner = Schedule::default();
        owner.add_systems(crate::target_apply::apply_target_assign_system);
        owner.run(world);
    }

    fn spawn_hit_entity(world: &mut World, id: u32) -> (Entity, Entity) {
        let root = world
            .spawn(WorldEntity {
                id,
                act_index: 1,
                kind: EntityKind::Pc,
            })
            .id();
        let hitbox = world
            .spawn((EntityHitbox { entity_id: id }, ChildOf(root)))
            .id();
        (root, hitbox)
    }

    fn hover_hit(depth: f32) -> HitData {
        HitData::new(Entity::PLACEHOLDER, depth, None, None)
    }

    fn set_hover(world: &mut World, hits: &[(Entity, f32)]) {
        let mut map = HoverMap::default();
        let entry = map.0.entry(PointerId::Mouse).or_default();
        for (entity, depth) in hits {
            entry.insert(*entity, hover_hit(*depth));
        }
        world.insert_resource(map);
    }

    fn send_click(world: &mut World, entity: Entity) {
        let msg = PointerClick {
            entity,
            pointer: Pointer::new(
                PointerId::Mouse,
                Location {
                    target: NormalizedRenderTarget::None {
                        width: 1,
                        height: 1,
                    },
                    position: Vec2::ZERO,
                },
            ),
            button: PointerButton::Primary,
            hit: hover_hit(1.0),
            duration: std::time::Duration::ZERO,
            count: 1,
        };
        world.resource_mut::<Messages<PointerClick>>().write(msg);
    }

    #[test]
    fn completed_camera_drag_does_not_activate_a_world_click() {
        use bevy::input::{
            mouse::{MouseButtonInput, MouseMotion, MouseWheel},
            ButtonState,
        };
        for held in [false, true] {
            let mut world = click_world();
            world.init_resource::<Time>();
            world.init_resource::<Messages<MouseButtonInput>>();
            world.init_resource::<Messages<MouseMotion>>();
            world.init_resource::<Messages<MouseWheel>>();
            world.init_resource::<Messages<bevy::window::CursorMoved>>();
            {
                let mut pointer = world.resource_mut::<crate::mouse::MousePointer>();
                pointer.left = true;
                pointer.cursor_pos = Some(if held {
                    Vec2::ZERO
                } else {
                    Vec2::new(9.0, 0.0)
                });
                pointer.left_track.press_pos = Some(Vec2::ZERO);
                pointer.left_track.held_secs = if held { 0.5 } else { 0.0 };
            }
            world
                .run_system_once(crate::mouse::collect_mouse_system)
                .unwrap();
            assert!(world.resource::<crate::mouse::MousePointer>().left_dragged);
            world
                .resource_mut::<Messages<MouseButtonInput>>()
                .write(MouseButtonInput {
                    button: MouseButton::Left,
                    state: ButtonState::Released,
                    window: Entity::PLACEHOLDER,
                });
            world
                .run_system_once(crate::mouse::collect_mouse_system)
                .unwrap();
            assert!(!world.resource::<crate::mouse::MousePointer>().left_dragged);
            let background = world.spawn_empty().id();
            send_click(&mut world, background);
            run_click(&mut world);
            assert!(matches!(world.resource::<InputMode>(), InputMode::World));

            world.resource_mut::<Messages<MouseButtonInput>>().clear();
            world.resource_mut::<Messages<PointerClick>>().clear();
            world
                .run_system_once(crate::mouse::collect_mouse_system)
                .unwrap();
            send_click(&mut world, background);
            run_click(&mut world);
            assert!(matches!(
                world.resource::<InputMode>(),
                InputMode::Menu(stack) if stack.commands.is_some()
            ));
        }
    }

    #[test]
    fn release_frame_motion_is_consumed_before_context_click_routing() {
        use bevy::input::{mouse::MouseButtonInput, ButtonState};
        use bevy::window::{CursorMoved, WindowEvent};
        for motion_before_release in [true, false] {
            for distance in [8.0, 9.0] {
                let mut world = click_world();
                world.init_resource::<Time>();
                world.init_resource::<Messages<MouseButtonInput>>();
                world.init_resource::<Messages<bevy::input::mouse::MouseMotion>>();
                world.init_resource::<Messages<bevy::input::mouse::MouseWheel>>();
                world.init_resource::<Messages<CursorMoved>>();
                world.init_resource::<Messages<WindowEvent>>();
                let collector = world.register_system(crate::mouse::collect_mouse_system);
                let cursor = |x| CursorMoved {
                    window: Entity::PLACEHOLDER,
                    position: Vec2::new(x, 0.0),
                    delta: None,
                };
                let button = |state| MouseButtonInput {
                    window: Entity::PLACEHOLDER,
                    button: MouseButton::Left,
                    state,
                };
                world.write_message(cursor(0.0));
                world.write_message(WindowEvent::CursorMoved(cursor(0.0)));
                world.write_message(button(ButtonState::Pressed));
                world.write_message(WindowEvent::MouseButtonInput(button(ButtonState::Pressed)));
                world.run_system(collector).unwrap();
                assert!(!world.resource::<crate::mouse::MousePointer>().left_dragged);
                let movement = WindowEvent::CursorMoved(cursor(distance));
                let release = WindowEvent::MouseButtonInput(button(ButtonState::Released));
                world.write_message(cursor(distance));
                world.write_message(button(ButtonState::Released));
                for event in if motion_before_release {
                    [movement, release]
                } else {
                    [release, movement]
                } {
                    world.write_message(event);
                }
                world.run_system(collector).unwrap();
                let background = world.spawn_empty().id();
                send_click(&mut world, background);
                run_click(&mut world);
                let dragged = motion_before_release && distance > 8.0;
                assert_eq!(
                    matches!(world.resource::<InputMode>(), InputMode::World),
                    dragged,
                    "before_release={motion_before_release}, distance={distance}"
                );
                if dragged {
                    world.resource_mut::<Messages<PointerClick>>().clear();
                    world.run_system(collector).unwrap();
                    send_click(&mut world, background);
                    run_click(&mut world);
                    assert!(matches!(
                        world.resource::<InputMode>(),
                        InputMode::Menu(stack) if stack.commands.is_some()
                    ));
                }
            }
        }
    }

    #[test]
    fn click_on_self_hitbox_sets_self_target() {
        let mut world = click_world();
        let (_root, hitbox) = spawn_hit_entity(&mut world, 7);
        set_hover(&mut world, &[(hitbox, 1.0)]);
        send_click(&mut world, hitbox);
        run_click(&mut world);
        assert_eq!(world.resource::<Target>().id, Some(7));
    }

    #[test]
    fn click_with_target_behind_self_hits_the_target() {
        let mut world = click_world();
        let (_self_root, self_box) = spawn_hit_entity(&mut world, 7);
        let (_other_root, other_box) = spawn_hit_entity(&mut world, 42);
        // Self's box is the nearer hit; the target behind it still wins, and
        // bevy emits one Click per hovered entity for the single press.
        set_hover(&mut world, &[(self_box, 1.0), (other_box, 5.0)]);
        send_click(&mut world, self_box);
        send_click(&mut world, other_box);
        run_click(&mut world);
        assert_eq!(world.resource::<Target>().id, Some(42));
        assert!(matches!(world.resource::<InputMode>(), InputMode::World));
    }

    /// kuluu-next-7m8.9.23: a click on a HUD node, such as a chat tab, in
    /// world input must not count as a click on empty ground.
    #[test]
    fn a_click_on_a_hud_node_does_not_open_commands() {
        let mut world = click_world();
        let tab = world.spawn(bevy::ui::ComputedNode::default()).id();
        set_hover(&mut world, &[(tab, 0.0)]);
        send_click(&mut world, tab);
        run_click(&mut world);
        assert!(matches!(world.resource::<InputMode>(), InputMode::World));
        assert_eq!(world.resource::<Target>().id, None);

        // A click on the ground with no target still opens Commands.
        let ground = world.spawn_empty().id();
        set_hover(&mut world, &[(ground, 0.0)]);
        send_click(&mut world, ground);
        run_click(&mut world);
        assert!(matches!(world.resource::<InputMode>(), InputMode::Menu(_)));
    }

    #[test]
    fn click_with_background_surface_still_targets_self() {
        // The observed regression: one physical click on self emitted a Click
        // for the self hitbox AND for an unresolvable full-window surface;
        // processed in the wrong order, the None resolution cleared the
        // just-set target.
        for background_first in [true, false] {
            let mut world = click_world();
            let (_root, hitbox) = spawn_hit_entity(&mut world, 7);
            let background = world.spawn_empty().id();
            set_hover(&mut world, &[(hitbox, 1.0), (background, 0.0)]);
            if background_first {
                send_click(&mut world, background);
                send_click(&mut world, hitbox);
            } else {
                send_click(&mut world, hitbox);
                send_click(&mut world, background);
            }
            run_click(&mut world);
            assert_eq!(
                world.resource::<Target>().id,
                Some(7),
                "background_first={background_first}"
            );
            assert!(matches!(world.resource::<InputMode>(), InputMode::World));
        }
    }

    #[test]
    fn background_only_click_clears_target() {
        let mut world = click_world();
        world.insert_resource(Target { id: Some(42) });
        let background = world.spawn_empty().id();
        set_hover(&mut world, &[(background, 0.0)]);
        send_click(&mut world, background);
        run_click(&mut world);
        assert_eq!(world.resource::<Target>().id, None);
    }

    #[test]
    fn click_on_new_entity_retargets() {
        assert_eq!(
            resolve_click_target(Some(17), Some(99), false),
            ClickResolution::Set(17),
        );
    }

    #[test]
    fn click_on_entity_with_no_target_sets_target() {
        assert_eq!(
            resolve_click_target(Some(17), None, false),
            ClickResolution::Set(17),
        );
    }

    #[test]
    fn click_on_already_selected_opens_menu() {
        assert_eq!(
            resolve_click_target(Some(17), Some(17), false),
            ClickResolution::OpenContextMenu,
        );
    }

    #[test]
    fn click_on_id_zero_with_target_clears() {
        assert_eq!(
            resolve_click_target(Some(0), Some(17), false),
            ClickResolution::Clear,
        );
    }

    #[test]
    fn click_on_id_zero_without_target_opens_menu() {
        assert_eq!(
            resolve_click_target(Some(0), None, false),
            ClickResolution::OpenContextMenu,
        );
    }

    #[test]
    fn self_is_clickable_in_third_person_only() {
        assert_eq!(self_hitbox_pickable(CameraMode::Chase), SELF_PICKABLE);
        assert_eq!(
            self_hitbox_pickable(CameraMode::FirstPerson),
            Pickable::IGNORE
        );
    }

    #[test]
    fn self_hitbox_reports_without_blocking_other_targets() {
        let pickable = self_hitbox_pickable(CameraMode::Chase);
        assert!(pickable.is_hoverable);
        assert!(!pickable.should_block_lower);
    }

    #[test]
    fn other_targets_outrank_self_at_any_depth() {
        // Target behind the player (self box is the nearer hit): it still wins.
        assert_eq!(choose_hovered_id([(7, 1.0), (42, 5.0)], Some(7)), Some(42));
        // Target in front of the player: nearest hit wins as usual.
        assert_eq!(choose_hovered_id([(7, 5.0), (42, 1.0)], Some(7)), Some(42));
        // Nearest of several non-self targets wins, self ignored.
        assert_eq!(
            choose_hovered_id([(42, 3.0), (43, 2.0), (7, 1.0)], Some(7)),
            Some(43)
        );
        // Self alone under the pointer stays selectable.
        assert_eq!(choose_hovered_id([(7, 1.0)], Some(7)), Some(7));
        assert_eq!(choose_hovered_id(std::iter::empty(), Some(7)), None);
    }

    #[test]
    fn self_gets_a_hitbox_that_follows_the_camera_mode() {
        use bevy::ecs::system::RunSystemOnce;

        let mut world = World::new();
        world.insert_resource(HitboxAssets {
            mesh: Handle::default(),
            material: Handle::default(),
        });
        world.insert_resource(CameraMode::Chase);
        let self_e = world
            .spawn((
                IsSelf,
                WorldEntity {
                    id: 7,
                    act_index: 1,
                    kind: EntityKind::Pc,
                },
                Transform::default(),
                Visibility::default(),
            ))
            .id();

        world.run_system_once(sync_entity_hitboxes).unwrap();
        let box_e = world
            .entity(self_e)
            .get::<HitboxChild>()
            .expect("self is a click target too")
            .0;
        assert_eq!(
            world.entity(box_e).get::<Pickable>().copied(),
            Some(SELF_PICKABLE),
        );

        world.insert_resource(CameraMode::FirstPerson);
        world.run_system_once(sync_entity_hitboxes).unwrap();
        assert_eq!(
            world.entity(box_e).get::<Pickable>().copied(),
            Some(Pickable::IGNORE),
        );
    }

    #[test]
    fn visual_origin_keeps_hitbox_with_the_body_and_releases_without_moving_authority() {
        use bevy::ecs::system::RunSystemOnce;
        use kuluu_render_core::components::ActorVisualPosition;
        let mut world = World::new();
        world.insert_resource(HitboxAssets {
            mesh: Handle::default(),
            material: Handle::default(),
        });
        world.insert_resource(CameraMode::Chase);
        let parent = Transform::from_xyz(4.0, 2.0, -3.0)
            .with_rotation(Quat::from_rotation_y(0.8))
            .with_scale(Vec3::splat(1.7));
        let position = Vec3::new(4.4, 2.0, -3.3);
        let actor = world
            .spawn((
                WorldEntity {
                    id: 1,
                    act_index: 1,
                    kind: EntityKind::Npc,
                },
                parent,
                ActorVisualPosition(position),
            ))
            .id();
        world.run_system_once(sync_entity_hitboxes).unwrap();
        let child = world.get::<HitboxChild>(actor).unwrap().0;
        let center = hitbox_dims(EntityKind::Npc, None).2;
        let local = world.get::<Transform>(child).unwrap().translation;
        let origin = parent
            .compute_affine()
            .transform_point3(local - Vec3::Y * center);
        assert!(origin.distance(position) < 1e-5);
        assert_eq!(*world.get::<Transform>(actor).unwrap(), parent);
        world.entity_mut(actor).remove::<ActorVisualPosition>();
        world.run_system_once(sync_entity_hitboxes).unwrap();
        assert_eq!(
            world.get::<Transform>(child).unwrap().translation,
            Vec3::Y * center
        );
    }

    #[test]
    fn click_on_empty_with_target_clears() {
        assert_eq!(
            resolve_click_target(None, Some(17), false),
            ClickResolution::Clear,
        );
    }

    #[test]
    fn click_on_empty_without_target_opens_menu() {
        assert_eq!(
            resolve_click_target(None, None, false),
            ClickResolution::OpenContextMenu,
        );
    }

    #[test]
    fn locked_click_neither_retargets_nor_clears() {
        assert_eq!(
            resolve_click_target(Some(17), Some(99), true),
            ClickResolution::Ignored,
        );
        assert_eq!(
            resolve_click_target(None, Some(99), true),
            ClickResolution::Ignored,
        );
        assert_eq!(
            resolve_click_target(Some(0), Some(99), true),
            ClickResolution::Ignored,
        );
    }

    #[test]
    fn locked_click_on_the_target_still_opens_its_menu() {
        assert_eq!(
            resolve_click_target(Some(17), Some(17), true),
            ClickResolution::OpenContextMenu,
        );
    }
}
