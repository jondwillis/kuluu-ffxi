//! Dynamic obstacles: RID door boxes, closed door leaves as
//! world-baked triangles, mobs as contact circles. Rebuilt every fixed tick
//! into [`ObstacleSet`] before dispatch — the slot the avian collider syncs
//! used; `step` is pure over it. Bevy space throughout: xz horizontal, y up.
//!
//! Doors: RID collision rects follow server animation independently of visible
//! leaves (research/XIClient/src/XIClient/source/World/Zone/Triggers/RidManager.cpp
//! RidManager::InitUnderscoreRid). Door groups with no RID entry fall back to
//! the leaf mesh — baked through its AUTHORED pose, which is the closed one —
//! as the solid geometry: walls for the sweep AND floors for the column probe
//! (a closed drawbridge). Any swing displacement means open or mid-swing and
//! the leaf drops out of the set.
//!
//! Lift platforms: an `@` group's leaves are baked the same way at the pose
//! `crate::elevators` gives them, so the platform is the floor under a rider at
//! whatever height it has reached, out to the mesh's own edge. The RID box is
//! only the carry region and stops short of the doorway, where the zone's
//! static collision has no floor of its own: the platform mesh is what bridges
//! the platform to the landing.
//!
//! Actors: a position and a size; the walker's contact test measures the 3D distance to it, so
//! an actor on a deck above or below does not block. [`ActorBlockPolicy`] chooses the kinds that block. Dead
//! entities (wire 0x0E hp 0), undrawn actors and self are never in the set.
//!
//! The `research/` and XIM citations in this file record history, not authority.
//! `docs/reference-citation-actors-walker-contracts.json` maps the audited ones to evidence or an open question.

use super::door_contact::DoorSection;
use bevy::prelude::*;
use ffxi_dat::zone_interaction::ZoneInteraction;
use ffxi_proto::decode::animation;
use kuluu_render::{
    components::{IsSelf, WorldEntity},
    mog_house::FurnitureCollisionBox,
    scene::ContactSizeLocator,
    zone_doors::{DoorPose, ZoneDoorLeaf, ZoneDoors},
};
use kuluu_snapshot::{Entity as WireEntity, EntityLook};
use std::collections::HashSet;

// FFXiMain.dll DoorOpen horizonxi-2023 RVA 0xAC5E0 / retail-2026-09 RVA 0xAD1E0 and DoorClose
// horizonxi-2023 RVA 0xAC670 / retail-2026-09 RVA 0xAD270 toggle RID collision through the RID
// flag setter horizonxi-2023 RVA 0x177F20 / retail-2026-09 RVA 0x17AC40 independently of visual
// schedulers.
pub(crate) fn rid_door_closed(rect: &ZoneInteraction, entities: &[WireEntity]) -> bool {
    !entities.iter().any(|entity| {
        matches!(entity.look, Some(EntityLook::Door { door_id: Some(id), .. })
            if id == rect.source_id.0)
            && entity.animation == animation::OPEN_DOOR
    })
}

pub(crate) fn rid_obstacle(rect: &ZoneInteraction) -> DoorObstacle {
    // research/XIClient/src/XIClient/source/World/Zone/Triggers/RidManager.cpp RidManager::InitUnderscoreRid.
    let mut door = box_obstacle(kuluu_render::dat_mzb::placement_bevy_transform(
        Vec3::from_array(rect.size).abs(),
        Vec3::new(0.0, rect.orientation[1], 0.0),
        Vec3::from_array(rect.position),
    ));
    door.section = DoorSection::from_rid(rect);
    door
}

/// The solid faces of a drawn furnishing's box.
pub(crate) fn furniture_obstacle(
    transform: &Transform,
    solid: &FurnitureCollisionBox,
) -> DoorObstacle {
    let cube = Mat4::from_translation((solid.min + solid.max) / 2.0)
        * Mat4::from_scale(solid.max - solid.min);
    box_obstacle(transform.to_matrix() * cube)
}

/// The solid faces of the unit cube centred on the origin, placed by `matrix`.
fn box_obstacle(matrix: Mat4) -> DoorObstacle {
    const HALF: f32 = 0.5;
    const CORNERS: [[f32; 3]; 8] = [
        [-HALF, -HALF, -HALF],
        [HALF, -HALF, -HALF],
        [-HALF, HALF, -HALF],
        [HALF, HALF, -HALF],
        [-HALF, -HALF, HALF],
        [HALF, -HALF, HALF],
        [-HALF, HALF, HALF],
        [HALF, HALF, HALF],
    ];
    const FACES: [[usize; 4]; 6] = [
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [0, 4, 6, 2],
        [1, 3, 7, 5],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
    ];
    let vertices = CORNERS.map(|v| matrix.transform_point3(Vec3::from_array(v)));
    let mut tris = Vec::new();
    for [a, b, c, d] in FACES {
        for [a, b, c] in [[a, b, c], [a, c, d]] {
            let v = [vertices[a], vertices[b], vertices[c]];
            let n = (v[1] - v[0]).cross(v[2] - v[0]).normalize_or_zero();
            if n != Vec3::ZERO {
                tris.push((v, n));
            }
        }
    }
    DoorObstacle {
        tris,
        min: vertices.into_iter().fold(Vec3::INFINITY, Vec3::min),
        max: vertices.into_iter().fold(Vec3::NEG_INFINITY, Vec3::max),
        section: None,
    }
}

/// The actor kinds that body-block the local walker.
///
/// [`ActorBlockPolicy::REFERENCE`] is the baseline. Paired trials on the pinned reference
/// (4cb22de, game 30261102_0) show these results in West Ronfaure. The local character
/// stops at a town NPC, an idle monster and an engaged monster. It walks through another
/// player in both directions. Pets are not observed yet; they keep blocking.
/// `EntityKind::Other` covers doors, "???" points and event triggers, and never blocks.
/// A server or era with player collision selects another value from an explicit plugin.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ActorBlockPolicy {
    pub players: bool,
    pub npcs: bool,
    pub monsters: bool,
    pub pets: bool,
}

impl ActorBlockPolicy {
    pub const REFERENCE: Self = Self {
        players: false,
        npcs: true,
        monsters: true,
        pets: true,
    };

    pub fn blocks(&self, kind: kuluu_snapshot::EntityKind) -> bool {
        use kuluu_snapshot::EntityKind;
        match kind {
            EntityKind::Pc => self.players,
            EntityKind::Npc => self.npcs,
            EntityKind::Mob => self.monsters,
            EntityKind::Pet => self.pets,
            EntityKind::Other => false,
        }
    }
}

impl Default for ActorBlockPolicy {
    fn default() -> Self {
        Self::REFERENCE
    }
}

/// One tick's dynamic obstacle set (bevy space: xz horizontal, y up).
#[derive(Resource, Default)]
pub struct ObstacleSet {
    /// Enabled RID boxes, fallback leaves and placed furniture boxes, in Bevy
    /// space.
    pub doors: Vec<DoorObstacle>,
    /// Mobs that body-block this tick.
    pub mobs: Vec<MobObstacle>,
    /// The local actor's contact size from its locator 44; `None` until its skeleton loads.
    pub self_size: Option<f32>,
}

/// An enabled door's solid geometry.
#[derive(Clone)]
pub struct DoorObstacle {
    /// World-space triangles through the authored (closed) pose, each with its
    /// winding-derived face normal (world space, bevy up).
    pub tris: Vec<([Vec3; 3], Vec3)>,
    /// Bounding box for cheap culling in both contact and column queries.
    pub min: Vec3,
    pub max: Vec3,
    /// The contact-cell section of a RID door. Without one, the box faces come after
    /// every cell face.
    pub section: Option<DoorSection>,
}

/// A mob's block position and contact size. The contact distance is 3D, so the height counts.
#[derive(Clone, Copy, Debug)]
pub struct MobObstacle {
    /// The wire entity id — stable identity for the contact budget.
    pub id: u32,
    pub center: Vec3,
    pub radius: f32,
}

/// Snapshot of a non-self entity's horizontal block radius, captured once from
/// the live model AABB (the wider ground-plane half-extent). The AABB lives on
/// a mesh DESCENDANT of the WorldEntity (WorldEntity -> actor_root -> mesh
/// child) and is updated every frame by `update_actor_mesh_aabbs`; we snapshot
/// it once the child exists rather than re-reading each tick — a walk cycle
/// barely moves the horizontal extent, and the former avian bridge thrashed its
/// broadphase resizing a collider per tick.
#[derive(Component, Clone, Copy)]
pub struct MobBlockRadius {
    pub radius: f32,
}

/// Snapshot pass (old `sync_mob_collider_radius`): insert [`MobBlockRadius`] on
/// each non-self actor once its descendant Aabb exists. Runs before the rebuild
/// so a freshly spawned mob blocks from the tick after its mesh is posed. A
/// degenerate or not-yet-posed bound (zero radius or height) is skipped and
/// retried on a later tick.
pub fn snapshot_mob_block_radius(
    mut commands: Commands,
    entities: Query<
        (Entity, Option<&Children>),
        (With<WorldEntity>, Without<IsSelf>, Without<MobBlockRadius>),
    >,
    children_q: Query<&Children>,
    aabb_q: Query<&bevy::camera::primitives::Aabb>,
) {
    for (entity, kids) in entities.iter() {
        let Some(kids) = kids else { continue };
        if let Some(aabb) = find_descendant_aabb(kids, &children_q, &aabb_q) {
            let he = aabb.half_extents;
            let radius = he.x.max(he.z);
            if radius > 1e-3 && he.y > 1e-3 {
                commands.entity(entity).insert(MobBlockRadius { radius });
            }
        }
    }
}

/// Depth-first search of an entity's descendants for the first `Aabb` (same
/// walk as the former avian bridge's radius snapshot).
fn find_descendant_aabb(
    kids: &Children,
    children_q: &Query<&Children>,
    aabb_q: &Query<&bevy::camera::primitives::Aabb>,
) -> Option<bevy::camera::primitives::Aabb> {
    for child in kids.iter() {
        if let Ok(aabb) = aabb_q.get(child) {
            return Some(*aabb);
        }
        if let Ok(grandkids) = children_q.get(child) {
            if let Some(aabb) = find_descendant_aabb(grandkids, children_q, aabb_q) {
                return Some(aabb);
            }
        }
    }
    None
}

/// "Is the texture drawn": a rendered mesh in the actor's subtree. InheritedVisibility so a real mob doesn't turn walk-through when the camera looks away (same test as the former avian bridge).
fn drawn_mesh_in(
    kids: &Children,
    children_q: &Query<&Children>,
    mesh_vis: &Query<&InheritedVisibility, With<Mesh3d>>,
) -> bool {
    for child in kids.iter() {
        if let Ok(vis) = mesh_vis.get(child) {
            if vis.get() {
                return true;
            }
        }
        if let Ok(k) = children_q.get(child) {
            if drawn_mesh_in(k, children_q, mesh_vis) {
                return true;
            }
        }
    }
    false
}

/// Rebuild [`ObstacleSet`] for this tick. Runs in FixedUpdate before dispatch.
///
/// Doors: bake the closed leaves' triangles through the authored pose. The
/// verts are mirror-correct via the full matrix and independent of the
/// current swing; only the CLOSED-ness gate is live state. A leaf collides
/// only while fully closed (zero authored pose); open or mid-swing doors are
/// passable, as are leaves whose mesh asset is still loading (retried next
/// tick) and degenerate faces (zero cross product).
///
/// Platforms: a lift platform's leaf bakes at its rendered pose - the swing
/// plus the lift-height override that replaces the authored y - so the
/// platform mesh is the floor at the height the elevator currently holds.
/// A leaf that is neither a door-routine group nor a platform is MZB-only:
/// the zone collision mesh owns it, not this set.
///
/// Furniture: a placed Mog House furnishing's box is solid like a door box.
/// The reference adds it to the same contact pass (`FFXiMain.dll` 30261102_0
/// VA 0x1016FF00).
///
/// Mobs: body-block rules, in order. Dead entities drop out on the tick they
/// die, no grace period: the wire 0x0E HPP byte is the server's HP truth
/// (vendor/server/src/map/packets/entity_update.cpp), so a corpse does not
/// enter the set and the contact budget cannot latch onto it.
/// 1. Dead ([`kuluu_snapshot::Entity::is_dead`]): no body-block, whatever kind or mesh.
/// 2. Kind: [`ActorBlockPolicy`] decides, whatever mesh the actor carries.
/// 3. Character kinds block only when their texture is actually drawn: an
///    undrawn actor is an invisible entity, walkable through.
pub fn rebuild_obstacles_system(
    doors_res: Res<ZoneDoors>,
    scene: Res<kuluu_render::snapshot::SceneState>,
    meshes: Res<Assets<Mesh>>,
    furniture_q: Query<(&Transform, &FurnitureCollisionBox)>,
    leaf_q: Query<(&ZoneDoorLeaf, &Children)>,
    mesh_children: Query<&Mesh3d>,
    mob_q: Query<
        (
            Entity,
            &WorldEntity,
            Option<&Children>,
            &Transform,
            &MobBlockRadius,
            Option<&ContactSizeLocator>,
        ),
        Without<IsSelf>,
    >,
    self_q: Query<&ContactSizeLocator, With<IsSelf>>,
    children_q: Query<&Children>,
    mesh_vis: Query<&InheritedVisibility, With<Mesh3d>>,
    policy: Res<ActorBlockPolicy>,
    mut dead_ids: Local<HashSet<u32>>,
    mut set: ResMut<ObstacleSet>,
) {
    let mut doors: Vec<_> = doors_res
        .collision_rects()
        .iter()
        .filter(|rect| rid_door_closed(rect, &scene.snapshot.entities))
        .map(rid_obstacle)
        .collect();
    doors.extend(
        furniture_q
            .iter()
            .map(|(transform, solid)| furniture_obstacle(transform, solid)),
    );
    for (leaf, kids) in leaf_q.iter() {
        if doors_res
            .collision_rects()
            .iter()
            .any(|rect| rect.rect_id() == leaf.four_cc)
        {
            continue;
        }
        let platform = doors_res.is_platform(leaf.four_cc);
        if !platform && doors_res.dir(leaf.four_cc).is_none() {
            continue;
        }
        let xform = if platform {
            leaf.posed_transform(doors_res.leaf_pose(leaf))
        } else {
            let pose = doors_res.pose(leaf.key());
            let closed = pose.rotation == Vec3::ZERO && pose.translation == Vec3::ZERO;
            if !closed {
                continue;
            }
            leaf.posed_transform(DoorPose::default())
        };
        let mut tris: Vec<([Vec3; 3], Vec3)> = Vec::new();
        for child in kids.iter() {
            let Ok(m3) = mesh_children.get(child) else {
                continue;
            };
            let Some(mesh) = meshes.get(m3.0.id()) else {
                continue;
            };
            let Some(positions) = mesh
                .attribute(Mesh::ATTRIBUTE_POSITION)
                .and_then(|a| a.as_float3())
            else {
                continue;
            };
            let Some(indices) = mesh.indices() else {
                continue;
            };
            let mut it = indices.iter();
            while let (Some(ia), Some(ib), Some(ic)) = (it.next(), it.next(), it.next()) {
                let v: [Vec3; 3] = [
                    xform.transform_point3(Vec3::from_array(*positions.get(ia).unwrap())),
                    xform.transform_point3(Vec3::from_array(*positions.get(ib).unwrap())),
                    xform.transform_point3(Vec3::from_array(*positions.get(ic).unwrap())),
                ];
                let n = (v[1] - v[0]).cross(v[2] - v[0]);
                if n.length_squared() < 1e-12 {
                    continue;
                }
                tris.push((v, n.normalize()));
            }
        }
        if tris.is_empty() {
            continue;
        }
        let mut min = Vec3::INFINITY;
        let mut max = Vec3::NEG_INFINITY;
        for (v, _) in &tris {
            for p in v.iter() {
                min = min.min(*p);
                max = max.max(*p);
            }
        }
        doors.push(DoorObstacle {
            tris,
            min,
            max,
            section: None,
        });
    }

    let mut mobs = Vec::new();
    dead_ids.clear();
    for e in &scene.snapshot.entities {
        if e.is_dead() {
            dead_ids.insert(e.id);
        }
    }
    for (_ent, we, kids, t, r, size) in mob_q.iter() {
        if dead_ids.contains(&we.id) {
            continue;
        }
        if !policy.blocks(we.kind) {
            continue;
        }
        let Some(kids) = kids else {
            continue;
        };
        if !drawn_mesh_in(kids, &children_q, &mesh_vis) {
            continue;
        }
        mobs.push(MobObstacle {
            id: we.id,
            center: t.translation,
            radius: size.and_then(|s| s.size).unwrap_or(r.radius),
        });
    }
    set.self_size = self_q.iter().next().and_then(|s| s.size);

    set.doors = doors;
    set.mobs = mobs;
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use kuluu_render::{dat_mzb::MzbCollisionGeometry, snapshot::SceneState};
    use kuluu_snapshot::{Entity, EntityKind};

    const GATE: [u8; 4] = *b"_6ww";
    pub(crate) const DOCK_POSITION: [f32; 3] = [18.000645, -2.385981, -59.55436];
    pub(crate) const DOCK_SIZE: [f32; 3] = [5.350002, 8.300005, 0.20000018];

    /// The terrain flags of the dock gate: the camera passes its box.
    pub(crate) const CAMERA_PASSES: u16 = 0x100;

    pub(crate) fn dock_dat(yaw: f32, rect_class: u32, size_sign: f32) -> Vec<u8> {
        dock_dat_with_flags(yaw, rect_class, size_sign, CAMERA_PASSES)
    }

    pub(crate) fn dock_dat_with_flags(
        yaw: f32,
        rect_class: u32,
        size_sign: f32,
        terrain_flags: u16,
    ) -> Vec<u8> {
        const CHUNK_HEADER: usize = 16;
        const RID_TABLE: usize = 0x30;
        const TABLE_HEADER: usize = 16;
        const ENTRY_SIZE: usize = 64;
        const POSITION: usize = 0;
        const CLASS: usize = 0x0C;
        const YAW: usize = 0x10;
        const SIZE: usize = 0x18;
        const SOURCE: usize = 0x24;
        const TERRAIN: usize = 0x30;
        let mut body = vec![0u8; RID_TABLE + TABLE_HEADER + ENTRY_SIZE];
        body[..4].copy_from_slice(b"RID\0");
        body[0x10..0x14].copy_from_slice(&(RID_TABLE as u32).to_le_bytes());
        body[RID_TABLE..RID_TABLE + 4].copy_from_slice(&1u32.to_le_bytes());
        let entry = &mut body[RID_TABLE + TABLE_HEADER..];
        for (base, values) in [
            (POSITION, DOCK_POSITION),
            (SIZE, DOCK_SIZE.map(|v| v * size_sign)),
        ] {
            for (i, value) in values.into_iter().enumerate() {
                entry[base + i * 4..base + (i + 1) * 4].copy_from_slice(&value.to_le_bytes());
            }
        }
        entry[CLASS..CLASS + 4].copy_from_slice(&rect_class.to_le_bytes());
        entry[YAW..YAW + 4].copy_from_slice(&yaw.to_le_bytes());
        entry[SOURCE..SOURCE + 4].copy_from_slice(&GATE);
        entry[TERRAIN..TERRAIN + 2].copy_from_slice(&terrain_flags.to_le_bytes());
        let mut dat = vec![0u8; CHUNK_HEADER];
        dat[..4].copy_from_slice(b"test");
        let units = ((CHUNK_HEADER + body.len()) / CHUNK_HEADER) as u32;
        dat[4..8].copy_from_slice(&((units << 7) | ffxi_dat::ChunkKind::Rid as u32).to_le_bytes());
        dat.extend(body);
        dat
    }

    fn snap_entity(id: u32, hp_pct: Option<u8>) -> Entity {
        Entity {
            id,
            act_index: 0,
            kind: EntityKind::Mob,
            name: None,
            pos: Default::default(),
            heading: 0,
            hp_pct,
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
        }
    }

    /// A drawn mob root (WorldEntity + block radius) with one visible mesh
    /// child, so it passes the body-block rules up to the dead check.
    fn spawn_drawn_mob(world: &mut World, id: u32, xz: Vec2) {
        world
            .spawn((
                WorldEntity {
                    id,
                    act_index: 0,
                    kind: EntityKind::Mob,
                },
                Transform::from_xyz(xz.x, 0.0, xz.y),
                MobBlockRadius { radius: 0.5 },
            ))
            .with_children(|p| {
                p.spawn((Mesh3d(Handle::default()), InheritedVisibility::VISIBLE));
            });
    }

    fn app_with_mobs(entities: Vec<Entity>) -> App {
        let mut scene = SceneState::default();
        scene.snapshot.entities = entities;
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(ZoneDoors::default())
            .init_resource::<ObstacleSet>()
            .init_resource::<ActorBlockPolicy>()
            .init_resource::<Assets<Mesh>>()
            .insert_resource(scene)
            .add_systems(Update, rebuild_obstacles_system);
        app
    }

    pub(crate) fn gate_entity(state: u8) -> WireEntity {
        WireEntity {
            id: 17_793_087,
            act_index: 63,
            kind: kuluu_snapshot::EntityKind::Other,
            name: None,
            pos: kuluu_snapshot::Vec3::default(),
            heading: 0,
            hp_pct: None,
            bt_target_id: 0,
            face_target: 0,
            position_update: None,
            claim_id: 0,
            speed: 0,
            speed_base: 0,
            look: Some(EntityLook::Door {
                size: 2,
                door_id: Some(GATE),
            }),
            animation: state,
            animationsub: 0,
            mount: None,
            status: 0,
            char_flags: kuluu_snapshot::CharFlags::default(),
            monstrosity: false,
            monster_name: None,
            costume: None,
            name_vis: None,
        }
    }

    fn walk_past_gate(obstacles: &ObstacleSet, yaw: f32) -> f32 {
        const STEP: f32 = 0.1;
        const TICKS: usize = 100;
        const START_OFFSET: f32 = 2.5;
        const DT: f32 = 1.0 / 60.0;
        let outward = Vec2::new(yaw.sin(), yaw.cos());
        let center = Vec2::new(DOCK_POSITION[0], DOCK_POSITION[2]);
        let mut pos = center + outward * START_OFFSET;
        let mut walker = super::super::Walker::default();
        let geom = MzbCollisionGeometry::default();
        for _ in 0..TICKS {
            let result = super::super::step::step(
                &geom,
                obstacles,
                &mut walker,
                pos.x,
                pos.y,
                DOCK_POSITION[1],
                -outward.x * STEP,
                -outward.y * STEP,
                STEP / DT,
                DT,
                false,
                false,
            );
            pos += Vec2::new(result.dx, result.dy);
        }
        (pos - center).dot(outward)
    }

    #[test]
    fn locator_contact_size_replaces_the_mesh_bound_and_feeds_self_size() {
        let mut app = app_with_mobs(vec![snap_entity(8, Some(50))]);
        spawn_drawn_mob(app.world_mut(), 8, Vec2::new(4.0, 0.0));
        let mob = app
            .world_mut()
            .query::<(bevy::prelude::Entity, &WorldEntity)>()
            .iter(app.world())
            .next()
            .map(|(e, _)| e)
            .unwrap();
        app.world_mut()
            .entity_mut(mob)
            .insert(ContactSizeLocator { size: Some(0.3) });
        app.world_mut()
            .spawn((IsSelf, ContactSizeLocator { size: Some(0.45) }));

        app.update();

        let set = app.world().resource::<ObstacleSet>();
        assert_eq!(set.mobs[0].radius, 0.3);
        assert_eq!(set.self_size, Some(0.45));
    }

    #[test]
    fn dead_mob_stops_body_blocking_live_one_keeps_it() {
        let mut app = app_with_mobs(vec![snap_entity(7, Some(0)), snap_entity(8, Some(50))]);
        spawn_drawn_mob(app.world_mut(), 7, Vec2::new(1.0, 0.0));
        spawn_drawn_mob(app.world_mut(), 8, Vec2::new(4.0, 0.0));

        app.update();

        let set = app.world().resource::<ObstacleSet>();
        assert_eq!(set.mobs.len(), 1, "only the live mob blocks");
        assert_eq!(set.mobs[0].id, 8);
    }

    #[test]
    fn a_placed_furnishing_box_is_solid_until_it_despawns() {
        let mut app = app_with_mobs(Vec::new());
        let bed = app
            .world_mut()
            .spawn((
                Transform::from_xyz(-4.8, 0.0, 1.8)
                    .with_rotation(Quat::from_rotation_x(std::f32::consts::PI)),
                FurnitureCollisionBox {
                    min: Vec3::new(-1.2, -1.0, -1.8),
                    max: Vec3::new(1.2, 0.35, 1.8),
                },
            ))
            .id();
        app.update();
        let set = app.world().resource::<ObstacleSet>();
        assert_eq!(set.doors.len(), 1);
        assert_eq!(set.doors[0].tris.len(), 12);
        assert!((set.doors[0].max - Vec3::new(-3.6, 1.0, 3.6)).length() < 1e-5);
        assert!((set.doors[0].min - Vec3::new(-6.0, -0.35, 0.0)).length() < 1e-5);
        app.world_mut().despawn(bed);
        app.update();
        assert!(app.world().resource::<ObstacleSet>().doors.is_empty());
    }

    /// The baseline policy follows the paired reference trials: NPCs and
    /// monsters block, other players and objects do not.
    #[test]
    fn reference_policy_selects_blocking_kinds() {
        let kinds = [
            (1, EntityKind::Pc),
            (2, EntityKind::Npc),
            (3, EntityKind::Mob),
            (4, EntityKind::Pet),
            (5, EntityKind::Other),
        ];
        let mut app = app_with_mobs(
            kinds
                .iter()
                .map(|&(id, _)| snap_entity(id, Some(100)))
                .collect(),
        );
        for (id, _) in kinds {
            spawn_drawn_mob(app.world_mut(), id, Vec2::new(id as f32, 0.0));
        }
        let mut query = app.world_mut().query::<&mut WorldEntity>();
        for mut world_entity in query.iter_mut(app.world_mut()) {
            world_entity.kind = kinds[world_entity.id as usize - 1].1;
        }
        app.update();
        let mut ids: Vec<u32> = app
            .world()
            .resource::<ObstacleSet>()
            .mobs
            .iter()
            .map(|mob| mob.id)
            .collect();
        ids.sort();
        assert_eq!(ids, [2, 3, 4]);

        app.insert_resource(ActorBlockPolicy {
            players: true,
            ..ActorBlockPolicy::REFERENCE
        });
        app.update();
        assert_eq!(app.world().resource::<ObstacleSet>().mobs.len(), 4);
    }

    /// No hp read yet (None) is not dead: the conservative default keeps
    /// blocking until the wire says otherwise.
    #[test]
    fn unknown_hp_still_blocks() {
        let mut app = app_with_mobs(vec![snap_entity(9, None)]);
        spawn_drawn_mob(app.world_mut(), 9, Vec2::new(1.0, 0.0));

        app.update();

        let set = app.world().resource::<ObstacleSet>();
        assert_eq!(set.mobs.len(), 1);
        assert_eq!(set.mobs[0].id, 9);
    }

    /// A lift platform is solid at the height the lift module gave it, not at
    /// its authored one: the rider stands on the mesh wherever it has climbed to.
    #[test]
    fn lift_platform_is_a_floor_at_its_current_height() {
        use kuluu_render::zone_doors::ZoneDoorLeaf;
        const SHAFT: [u8; 4] = *b"@6l0";
        const AUTHORED_FFXI_Y: f32 = 1.97;
        const RAISED_FFXI_Y: f32 = -9.98;
        let placement = ffxi_dat::mzb::MmbPlacement {
            id: [0; 16],
            trans: [-56.0, AUTHORED_FFXI_Y, 12.0],
            rot: [0.0; 3],
            scale: [1.0; 3],
            block_id: u32::from_le_bytes(SHAFT),
            lod_near: 0.0,
            lod_mid: 0.0,
            lod_far: 0.0,
            special_effects: 0,
            area_resource_id: 0,
            sub_area_link: 0,
            light_references: [0; ffxi_dat::mzb::LIGHT_REFERENCE_COUNT],
        };
        let mut app = App::new();
        app.insert_resource(ZoneDoors::default())
            .init_resource::<SceneState>()
            .init_resource::<Assets<Mesh>>()
            .init_resource::<ObstacleSet>()
            .init_resource::<ActorBlockPolicy>()
            .add_systems(Update, rebuild_obstacles_system);
        let slab = app
            .world_mut()
            .resource_mut::<Assets<Mesh>>()
            .add(Mesh::from(Cuboid::new(6.0, 0.2, 6.0)));
        app.world_mut()
            .spawn(ZoneDoorLeaf::new(0, &placement))
            .with_children(|p| {
                p.spawn(Mesh3d(slab));
            });

        app.update();
        assert!(
            app.world().resource::<ObstacleSet>().doors.is_empty(),
            "no lift height known: the group is not a door and stays MZB-only"
        );

        let four_cc = u32::from_le_bytes(SHAFT);
        for ffxi_y in [AUTHORED_FFXI_Y, RAISED_FFXI_Y] {
            app.world_mut()
                .resource_mut::<ZoneDoors>()
                .set_platform_height(four_cc, ffxi_y);
            app.update();
            let set = app.world().resource::<ObstacleSet>();
            assert_eq!(set.doors.len(), 1);
            let top = set.doors[0].max.y;
            let expected = -ffxi_y + 0.1;
            assert!(
                (top - expected).abs() < 1e-3,
                "platform top {top} for lift height {ffxi_y}, expected {expected}"
            );
            assert!(
                (set.doors[0].max.x + 53.0).abs() < 1e-3
                    && (set.doors[0].min.x + 59.0).abs() < 1e-3,
                "the mesh footprint, not the RID box, is the floor: {:?}..{:?}",
                set.doors[0].min,
                set.doors[0].max
            );
        }
    }

    #[test]
    fn transport_dock_collision_contract() {
        for (yaw, class, sign) in [
            (0.0, 0, 1.0),
            (std::f32::consts::FRAC_PI_2, 0, 1.0),
            (0.71, 500, -1.0),
        ] {
            let doors = ZoneDoors::from_dat(&dock_dat(yaw, class, sign));
            assert!(
                doors.dir(u32::from_le_bytes(GATE)).is_none(),
                "gate has no visual routine"
            );
            assert_eq!(doors.collision_rects().len(), 1);
            let mut app = App::new();
            app.insert_resource(doors)
                .init_resource::<SceneState>()
                .init_resource::<Assets<Mesh>>()
                .init_resource::<ObstacleSet>()
                .init_resource::<ActorBlockPolicy>()
                .add_systems(Update, rebuild_obstacles_system);
            for state in [
                None,
                Some(animation::CLOSE_DOOR),
                Some(animation::OPEN_DOOR),
                Some(animation::CLOSE_DOOR),
            ] {
                app.world_mut()
                    .resource_mut::<SceneState>()
                    .snapshot
                    .entities = state.map(gate_entity).into_iter().collect();
                app.update();
                let obstacles = app.world().resource::<ObstacleSet>();
                let position = walk_past_gate(obstacles, yaw);
                if state == Some(animation::OPEN_DOOR) {
                    assert!(obstacles.doors.is_empty());
                    assert!(
                        position < -5.0,
                        "open gate must permit boarding: {position}"
                    );
                } else {
                    assert_eq!(obstacles.doors.len(), 1);
                    assert_eq!(obstacles.doors[0].tris.len(), 12);
                    for (tri, normal) in &obstacles.doors[0].tris {
                        if normal.y > 0.9 {
                            assert!((tri[0].y - obstacles.doors[0].max.y).abs() < 0.0001, "the upper face must remain upward-facing with signed source extents");
                        }
                    }
                    assert!(position > 0.0, "closed gate must stop boarding: {position}");
                }
            }
            app.insert_resource(ZoneDoors::default());
            app.update();
            assert!(app.world().resource::<ObstacleSet>().doors.is_empty());
        }
    }
}
