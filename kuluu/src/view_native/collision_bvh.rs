use bevy::prelude::*;
use bevy::tasks::{block_on, poll_once, AsyncComputeTaskPool, Task};
use ffxi_dat::zone_interaction::ZoneInteraction;
use kuluu_render::components::{CameraFaces, CameraOccluder};
use kuluu_render::dat_mzb::{DrawDistance, MzbCollisionGeometry};
use kuluu_render::snapshot::SceneState;
use kuluu_render::zone_doors::ZoneDoors;

const LEAF_THRESHOLD: usize = 16;

/// The camera-collision BVH of the loaded zone, with the main DAT it came from.
/// `None` while no zone collision geometry is published.
#[derive(Resource, Default)]
pub struct ZoneCollisionBvh(pub Option<CollisionBvh>);

impl ZoneCollisionBvh {
    /// The tree, unless it came from a DAT other than `file_id`, the one of the zone the player is
    /// in. The previous zone's tree outlives a zone change by the quiet time before a build.
    pub(crate) fn of_zone(&self, file_id: Option<u32>) -> Option<&CollisionBvh> {
        self.0.as_ref().filter(|bvh| {
            bvh.source_file_id
                .zip(file_id)
                .is_none_or(|(source, zone)| source == zone)
        })
    }
}

/// The closed RID door boxes of the loaded zone, which the camera tests beside
/// [`ZoneCollisionBvh`].
///
/// The reference builds a box mesh for each RID entry whose source starts with `_` and files it
/// with the zone's collision triangles. An open door marks its box skipped. So every camera
/// segment test and floor or ceiling probe sees a closed door box as two-sided terrain
/// (docs/camera-door-box-collision-reference-research-20261205.json), unless its entry says that
/// the camera passes it ([`ZoneInteraction::camera_passes_box`]). Kuluu keeps the boxes in
/// their own small BVH, so a door that opens or closes rebuilds only this set.
#[derive(Resource, Default)]
pub struct CameraDoorBoxes {
    bvh: Option<CollisionBvh>,
    /// The rects in `bvh`, so an unchanged closed set skips the rebuild.
    closed: Vec<ZoneInteraction>,
}

impl CameraDoorBoxes {
    /// A set that holds `closed` door rects as boxes.
    pub(crate) fn from_closed(closed: Vec<ZoneInteraction>) -> Self {
        let triangles: Vec<[Vec3; 3]> = closed
            .iter()
            .flat_map(|rect| super::walker::obstacles::rid_obstacle(rect).tris)
            .map(|(triangle, _)| triangle)
            .collect();
        Self {
            bvh: (!triangles.is_empty()).then(|| build_bvh_with_leaf_offsets(triangles)),
            closed,
        }
    }

    /// The closed boxes, or `None` while no door box is closed.
    pub fn bvh(&self) -> Option<&CollisionBvh> {
        self.bvh.as_ref()
    }
}

/// Ordering points for consumers of [`ZoneCollisionBvh`] and [`CameraDoorBoxes`].
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub enum ZoneCollisionBvhSystems {
    /// Rebuilds the BVH from settled zone collision geometry, and the door boxes from door state.
    Rebuild,
}

/// The zone BVH build that is due or running.
#[derive(Resource, Default)]
struct ZoneCollisionBvhBuild {
    /// Seconds since the last geometry change, while a build waits for the geometry to settle.
    quiet: Option<f32>,
    task: Option<Task<CollisionBvh>>,
}

/// Sole producer of [`ZoneCollisionBvh`] from `MzbCollisionGeometry`, and of [`CameraDoorBoxes`]
/// from `ZoneDoors`. Without a geometry provider the BVH stays `None`. The zone BVH builds on an
/// [`AsyncComputeTaskPool`] thread, and the previous tree stays until the new one lands.
pub struct ZoneCollisionBvhPlugin;

impl Plugin for ZoneCollisionBvhPlugin {
    fn build(&self, app: &mut App) {
        use super::AppPhase;
        app.init_resource::<ZoneCollisionBvh>()
            .init_resource::<CameraDoorBoxes>()
            .init_resource::<ZoneCollisionBvhBuild>()
            .add_systems(
                Update,
                build_zone_collision_bvh_system
                    .in_set(ZoneCollisionBvhSystems::Rebuild)
                    .run_if(in_state(AppPhase::InGame).or_else(in_state(AppPhase::Launcher))),
            )
            .add_systems(
                Update,
                build_camera_door_boxes_system
                    .in_set(ZoneCollisionBvhSystems::Rebuild)
                    .run_if(in_state(AppPhase::InGame)),
            )
            .add_systems(OnExit(AppPhase::InGame), retire_zone_collision_bvh);
    }
}

fn retire_zone_collision_bvh(
    mut zone_bvh: ResMut<ZoneCollisionBvh>,
    mut build: ResMut<ZoneCollisionBvhBuild>,
    mut door_boxes: ResMut<CameraDoorBoxes>,
) {
    zone_bvh.0 = None;
    build.task = None;
    *door_boxes = CameraDoorBoxes::default();
}

/// Keeps [`CameraDoorBoxes`] on the zone's closed RID door boxes, without those that the camera
/// passes ([`ZoneInteraction::camera_passes_box`]). A door counts as closed by the same rule the
/// walker's obstacle set uses.
pub fn build_camera_door_boxes_system(
    doors: Option<Res<ZoneDoors>>,
    scene: Option<Res<SceneState>>,
    mut door_boxes: ResMut<CameraDoorBoxes>,
) {
    let closed: Vec<ZoneInteraction> = match (doors, scene) {
        (Some(doors), Some(scene)) => doors
            .collision_rects()
            .iter()
            .filter(|rect| {
                !rect.camera_passes_box()
                    && super::walker::obstacles::rid_door_closed(rect, &scene.snapshot.entities)
            })
            .copied()
            .collect(),
        _ => Vec::new(),
    };
    if closed != door_boxes.closed {
        *door_boxes = CameraDoorBoxes::from_closed(closed);
    }
}

#[derive(Component)]
pub struct CollisionBvh {
    nodes: Vec<BvhNode>,

    triangles: Vec<[Vec3; 3]>,
    source_file_id: Option<u32>,
}

impl CollisionBvh {
    pub(crate) fn source_file_id(&self) -> Option<u32> {
        self.source_file_id
    }

    /// This tree as if it was built from the DAT `file_id`.
    #[cfg(test)]
    pub(crate) fn with_source_file(mut self, file_id: u32) -> Self {
        self.source_file_id = Some(file_id);
        self
    }

    pub fn root_aabb(&self) -> Option<(Vec3, Vec3)> {
        self.nodes.first().map(|n| (n.aabb_min, n.aabb_max))
    }

    #[allow(dead_code)]
    pub fn tri_count(&self) -> usize {
        self.triangles.len()
    }

    #[allow(dead_code)]
    pub fn ray_cast_brute_force(&self, origin: Vec3, dir: Vec3, max_t: f32) -> Option<f32> {
        let mut hit_t = max_t;
        let mut hit_any = false;
        for tri in &self.triangles {
            if let Some(t) = ray_tri_intersect(origin, dir, tri[0], tri[1], tri[2]) {
                if t < hit_t {
                    hit_t = t;
                    hit_any = true;
                }
            }
        }
        hit_any.then_some(hit_t)
    }
}

struct BvhNode {
    aabb_min: Vec3,
    aabb_max: Vec3,

    left: u32,
    right: u32,

    count: u32,
}

impl CollisionBvh {
    pub fn ray_cast(&self, origin: Vec3, dir: Vec3, max_t: f32) -> Option<f32> {
        if self.nodes.is_empty() {
            return None;
        }

        let inv_dir = Vec3::new(1.0 / dir.x, 1.0 / dir.y, 1.0 / dir.z);

        let mut stack = [0u32; 64];
        let mut sp = 1usize;
        stack[0] = 0;

        let mut hit_t = max_t;

        while sp > 0 {
            sp -= 1;
            let idx = stack[sp] as usize;
            let node = &self.nodes[idx];
            if !aabb_ray_intersects(node.aabb_min, node.aabb_max, origin, inv_dir, hit_t) {
                continue;
            }
            if node.right == u32::MAX {
                let start = node.left as usize;
                let end = start + node.count as usize;
                for tri in &self.triangles[start..end] {
                    if let Some(t) = ray_tri_intersect(origin, dir, tri[0], tri[1], tri[2]) {
                        if t < hit_t {
                            hit_t = t;
                        }
                    }
                }
            } else {
                if sp + 2 <= stack.len() {
                    stack[sp] = node.left;
                    stack[sp + 1] = node.right;
                    sp += 2;
                }
            }
        }

        (hit_t < max_t).then_some(hit_t)
    }

    pub fn from_world_triangles(triangles: Vec<[Vec3; 3]>) -> Self {
        build_bvh_with_leaf_offsets(triangles)
    }

    fn build(triangles: Vec<[Vec3; 3]>) -> Self {
        if triangles.is_empty() {
            return Self {
                nodes: Vec::new(),
                triangles,
                source_file_id: None,
            };
        }

        let mut indices: Vec<u32> = (0..triangles.len() as u32).collect();
        let centroids: Vec<Vec3> = triangles
            .iter()
            .map(|t| (t[0] + t[1] + t[2]) / 3.0)
            .collect();

        let mut nodes: Vec<BvhNode> = Vec::with_capacity(triangles.len() * 2);

        nodes.push(placeholder_node());
        build_recursive(0, &mut nodes, &mut indices, &triangles, &centroids, 0);

        let reordered: Vec<[Vec3; 3]> = indices.iter().map(|&i| triangles[i as usize]).collect();

        Self {
            nodes,
            triangles: reordered,
            source_file_id: None,
        }
    }
}

fn placeholder_node() -> BvhNode {
    BvhNode {
        aabb_min: Vec3::ZERO,
        aabb_max: Vec3::ZERO,
        left: 0,
        right: 0,
        count: 0,
    }
}

fn build_recursive(
    node_idx: usize,
    nodes: &mut Vec<BvhNode>,
    indices: &mut [u32],
    triangles: &[[Vec3; 3]],
    centroids: &[Vec3],
    depth: u32,
) {
    let (aabb_min, aabb_max) = compute_aabb(indices, triangles);

    if indices.len() <= LEAF_THRESHOLD || depth >= 32 {
        nodes[node_idx] = BvhNode {
            aabb_min,
            aabb_max,

            left: 0,
            right: u32::MAX,
            count: indices.len() as u32,
        };
        return;
    }

    let (cmin, cmax) = compute_centroid_aabb(indices, centroids);
    let extent = cmax - cmin;
    let axis = if extent.x > extent.y && extent.x > extent.z {
        0
    } else if extent.y > extent.z {
        1
    } else {
        2
    };

    let mid = indices.len() / 2;
    indices.select_nth_unstable_by(mid, |&a, &b| {
        let ca = centroids[a as usize][axis];
        let cb = centroids[b as usize][axis];
        ca.partial_cmp(&cb).unwrap_or(std::cmp::Ordering::Equal)
    });

    if extent[axis] < 1e-6 {
        nodes[node_idx] = BvhNode {
            aabb_min,
            aabb_max,
            left: 0,
            right: u32::MAX,
            count: indices.len() as u32,
        };
        return;
    }

    let (left_indices, right_indices) = indices.split_at_mut(mid);

    let left_node_idx = nodes.len();
    nodes.push(placeholder_node());
    let right_node_idx = nodes.len();
    nodes.push(placeholder_node());

    build_recursive(
        left_node_idx,
        nodes,
        left_indices,
        triangles,
        centroids,
        depth + 1,
    );
    build_recursive(
        right_node_idx,
        nodes,
        right_indices,
        triangles,
        centroids,
        depth + 1,
    );

    nodes[node_idx] = BvhNode {
        aabb_min,
        aabb_max,
        left: left_node_idx as u32,
        right: right_node_idx as u32,
        count: 0,
    };
}

fn compute_aabb(indices: &[u32], triangles: &[[Vec3; 3]]) -> (Vec3, Vec3) {
    let mut mn = Vec3::splat(f32::INFINITY);
    let mut mx = Vec3::splat(f32::NEG_INFINITY);
    for &i in indices {
        let tri = &triangles[i as usize];
        for v in tri {
            mn = mn.min(*v);
            mx = mx.max(*v);
        }
    }
    (mn, mx)
}

fn compute_centroid_aabb(indices: &[u32], centroids: &[Vec3]) -> (Vec3, Vec3) {
    let mut mn = Vec3::splat(f32::INFINITY);
    let mut mx = Vec3::splat(f32::NEG_INFINITY);
    for &i in indices {
        let c = centroids[i as usize];
        mn = mn.min(c);
        mx = mx.max(c);
    }
    (mn, mx)
}

fn aabb_ray_intersects(mn: Vec3, mx: Vec3, origin: Vec3, inv_dir: Vec3, max_t: f32) -> bool {
    let t1 = (mn - origin) * inv_dir;
    let t2 = (mx - origin) * inv_dir;
    let tmin = t1.min(t2);
    let tmax = t1.max(t2);
    let near = tmin.x.max(tmin.y).max(tmin.z);
    let far = tmax.x.min(tmax.y).min(tmax.z);
    near <= far && far >= 0.0 && near <= max_t
}

/// The distance along `dir` to a triangle, either face. A ray that starts on the triangle hits it at
/// 0, as the reference's camera segment does: it drops only a negative distance
/// (docs/charts/camera-ceiling-collision.md, "A look point on a wall plane").
fn ray_tri_intersect(orig: Vec3, dir: Vec3, v0: Vec3, v1: Vec3, v2: Vec3) -> Option<f32> {
    const EPS: f32 = 1e-7;
    let e1 = v1 - v0;
    let e2 = v2 - v0;
    let h = dir.cross(e2);
    let a = e1.dot(h);
    if a.abs() < EPS {
        return None;
    }
    let f = 1.0 / a;
    let s = orig - v0;
    let u = f * s.dot(h);
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = s.cross(e1);
    let v = f * dir.dot(q);
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = f * e2.dot(q);
    (t >= 0.0).then_some(t)
}

pub fn build_collision_bvh_system(
    mut commands: Commands,
    draw: Res<DrawDistance>,
    scene_state: Res<kuluu_render::snapshot::SceneState>,
    query: Query<
        (Entity, &Mesh3d, &GlobalTransform, Option<&CameraFaces>),
        (With<CameraOccluder>, Without<CollisionBvh>),
    >,
    meshes: Res<Assets<Mesh>>,
) {
    let in_mog_house = scene_state.snapshot.myroom.is_some();
    if !super::camera_collision::camera_collides_with_mmb(
        draw.camera_collision_source,
        in_mog_house,
    ) {
        return;
    }
    for (entity, mesh3d, global, faces) in query.iter() {
        let Some(mesh) = meshes.get(mesh3d.0.id()) else {
            continue;
        };
        let Some(positions) = mesh
            .attribute(Mesh::ATTRIBUTE_POSITION)
            .and_then(|a| a.as_float3())
        else {
            continue;
        };
        let indices: Vec<usize> = match (faces, mesh.indices()) {
            (Some(faces), _) => faces.0.iter().map(|&i| i as usize).collect(),
            (None, Some(indices)) => indices.iter().collect(),
            (None, None) => continue,
        };

        let xform = global.to_matrix();
        let tris: Vec<[Vec3; 3]> = indices
            .as_chunks::<3>()
            .0
            .iter()
            .map(|t| t.map(|i| xform.transform_point3(Vec3::from_array(positions[i]))))
            .collect();

        let tri_count = tris.len();
        if tri_count == 0 {
            continue;
        }
        let bvh = build_bvh_with_leaf_offsets(tris);
        debug!(
            entity = ?entity,
            triangles = tri_count,
            nodes = bvh.nodes.len(),
            "built collision BVH for CameraOccluder"
        );
        commands.entity(entity).insert(bvh);
    }
}

const BVH_REBUILD_QUIET_SECS: f32 = 1.0;

fn build_zone_collision_bvh_system(
    geom: Option<Res<MzbCollisionGeometry>>,
    mut zone_bvh: ResMut<ZoneCollisionBvh>,
    mut build: ResMut<ZoneCollisionBvhBuild>,
    time: Res<Time>,
) {
    let Some(geom) = geom else {
        build.task = None;
        return;
    };
    // Zone geometry streams in chunk-by-chunk; rebuilding the full BVH on
    // every chunk wastes a build per chunk. Wait until the geometry has been
    // quiet before building once. A change also makes a running build stale.
    if geom.is_changed() {
        build.task = None;
        build.quiet = Some(0.0);
        return;
    }
    let finished = build
        .task
        .as_mut()
        .and_then(|task| block_on(poll_once(task)));
    if let Some(bvh) = finished {
        build.task = None;
        zone_bvh.0 = Some(bvh);
    }
    let Some(quiet) = build.quiet.as_mut() else {
        return;
    };
    *quiet += time.delta_secs();
    if *quiet < BVH_REBUILD_QUIET_SECS {
        return;
    }
    build.quiet = None;
    if geom.tri_count() == 0 {
        zone_bvh.0 = None;
        return;
    }
    build.task = Some(spawn_zone_bvh_build(&geom));
}

/// Builds the camera BVH of `geom` off the main thread. The triangles are copied out here because
/// the task cannot borrow the resource.
fn spawn_zone_bvh_build(geom: &MzbCollisionGeometry) -> Task<CollisionBvh> {
    let triangles = geom.camera_triangles();
    let skipped = geom.tri_count() - triangles.len();
    let source_file_id = geom.source_file_id();
    AsyncComputeTaskPool::get().spawn(async move {
        let mut bvh = CollisionBvh::from_world_triangles(triangles);
        bvh.source_file_id = source_file_id;
        debug!(
            triangles = bvh.triangles.len(),
            skipped,
            nodes = bvh.nodes.len(),
            "built zone-level MZB collision BVH"
        );
        bvh
    })
}

fn build_bvh_with_leaf_offsets(triangles: Vec<[Vec3; 3]>) -> CollisionBvh {
    let mut bvh = CollisionBvh::build(triangles);
    if bvh.nodes.is_empty() {
        return bvh;
    }

    let mut offset: u32 = 0;
    patch_leaf_offsets(&mut bvh.nodes, 0, &mut offset);
    bvh
}

fn patch_leaf_offsets(nodes: &mut [BvhNode], idx: usize, offset: &mut u32) {
    let (right, count) = (nodes[idx].right, nodes[idx].count);
    if right == u32::MAX {
        nodes[idx].left = *offset;
        *offset += count;
    } else {
        let l = nodes[idx].left as usize;
        let r = right as usize;
        patch_leaf_offsets(nodes, l, offset);
        patch_leaf_offsets(nodes, r, offset);
    }
}

#[cfg(test)]
mod bvh_tests {
    use super::*;
    use kuluu_render::dat_mzb::{build_collision_geometry, load_mzb_placed};

    /// The chase camera pulls in on the first `ray_cast` hit between the player
    /// anchor and the camera, so a traversal that misses a surface brute force
    /// finds is a camera that clips through it. Sweeps the orbit around a Lower
    /// Jeuno spot with a roof slab beside it. Skips without a retail DAT.
    #[test]
    fn zone_bvh_ray_cast_agrees_with_brute_force() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        bevy::tasks::AsyncComputeTaskPool::get_or_init(bevy::tasks::TaskPool::new);
        let (submeshes, instances) = load_mzb_placed(&root, 345, None).expect("load DAT 345");
        let geom = build_collision_geometry(&submeshes, &instances, Some(345));
        // Same entry point the system uses, so the two can't drift.
        let tris = kuluu_render::dat_mzb::MzbCollisionGeometry::from_block(geom).camera_triangles();
        assert!(tris.len() > 40_000, "zone 345 collision unexpectedly small");
        let bvh = CollisionBvh::from_world_triangles(tris);

        // ffxi (18.06, 40.93, -1.00) -> bevy, plus the third-person anchor rise.
        let anchor = Vec3::new(18.06, 1.0 + 2.3 * 0.55, -40.93);
        let wanted = 15.0;

        let mut mismatches = Vec::new();
        for yaw_i in 0..72 {
            let yaw = yaw_i as f32 * std::f32::consts::TAU / 72.0;
            for pitch_i in -3..=6 {
                let pitch = pitch_i as f32 * 0.15;
                let (cos_p, sin_p) = (pitch.cos(), pitch.sin());
                let dir = Vec3::new(yaw.sin() * cos_p, sin_p, yaw.cos() * cos_p);
                let fast = bvh.ray_cast(anchor, dir, wanted);
                let brute = bvh.ray_cast_brute_force(anchor, dir, wanted);
                let agree = match (fast, brute) {
                    (None, None) => true,
                    (Some(a), Some(b)) => (a - b).abs() < 1e-3,
                    _ => false,
                };
                if !agree {
                    mismatches.push((yaw, pitch, fast, brute));
                }
            }
        }
        assert!(
            mismatches.is_empty(),
            "BVH traversal disagreed with brute force on {} of 720 camera rays; \
             first: {:?}",
            mismatches.len(),
            mismatches.first()
        );
    }

    /// The camera BVH is built from the filtered set, so its triangle count must
    /// be short by exactly the skip set — a filter applied to the wrong list, or
    /// applied after `CollisionBvh::build` reorders, shows up here.
    #[test]
    fn zone_camera_bvh_drops_the_skip_set() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        bevy::tasks::AsyncComputeTaskPool::get_or_init(bevy::tasks::TaskPool::new);
        let (submeshes, instances) = load_mzb_placed(&root, 345, None).expect("load DAT 345");
        let geom = build_collision_geometry(&submeshes, &instances, Some(345));

        let skipped = geom.camera_skip.iter().filter(|s| **s).count();
        assert!(skipped > 0, "zone 345 has a nonempty skip set");
        let total = geom.tri_count();
        let tris = kuluu_render::dat_mzb::MzbCollisionGeometry::from_block(geom).camera_triangles();
        assert_eq!(
            CollisionBvh::from_world_triangles(tris).tri_count(),
            total - skipped
        );
    }

    /// A zone whose triangles are all filtered out by the camera skip set
    /// yields an empty BVH: the ray casts come back None.
    #[test]
    fn empty_triangle_list_builds_a_bvh_that_never_hits() {
        let bvh = CollisionBvh::from_world_triangles(Vec::new());
        assert_eq!(bvh.tri_count(), 0);
        assert!(bvh.root_aabb().is_none());
        assert_eq!(bvh.ray_cast(Vec3::ZERO, Vec3::Z, 100.0), None);
        assert_eq!(bvh.ray_cast_brute_force(Vec3::ZERO, Vec3::Z, 100.0), None);
    }

    /// Traversal must agree with brute force on the smallest non-empty build,
    /// where the tree is a single leaf covering the whole triangle list.
    #[test]
    fn a_mesh_with_camera_faces_collides_by_those_faces_only() {
        use bevy::asset::RenderAssetUsages;
        use bevy::mesh::{Indices, PrimitiveTopology};
        let mut app = App::new();
        app.init_resource::<DrawDistance>()
            .init_resource::<kuluu_render::snapshot::SceneState>()
            .init_resource::<Assets<Mesh>>()
            .add_systems(Update, build_collision_bvh_system);
        app.world_mut()
            .resource_mut::<kuluu_render::snapshot::SceneState>()
            .snapshot
            .myroom = Some(kuluu_snapshot::MyRoom {
            model: 0x0121,
            sub_map: 0,
        });
        let face = |z: f32| [[-1.0, -1.0, z], [1.0, -1.0, z], [0.0, 1.0, z]];
        let mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, [face(1.0), face(2.0)].concat())
        .with_inserted_indices(Indices::U32((0..6).collect()));
        let mesh = app.world_mut().resource_mut::<Assets<Mesh>>().add(mesh);
        let occluder = (CameraOccluder, Mesh3d(mesh), GlobalTransform::IDENTITY);
        let whole = app.world_mut().spawn(occluder.clone()).id();
        let faces = CameraFaces([3, 4, 5].into());
        let part = app.world_mut().spawn((occluder, faces)).id();
        app.update();
        let [whole, part] = [whole, part].map(|entity| {
            let bvh = app.world().get::<CollisionBvh>(entity).unwrap();
            bvh.ray_cast(Vec3::ZERO, Vec3::Z, 3.0)
        });
        assert_eq!(whole, Some(1.0));
        assert_eq!(part, Some(2.0));
    }

    #[test]
    fn single_triangle_bvh_hits_at_the_brute_force_distance() {
        let tri = [
            Vec3::new(-1.0, -1.0, 5.0),
            Vec3::new(1.0, -1.0, 5.0),
            Vec3::new(0.0, 1.0, 5.0),
        ];
        let bvh = CollisionBvh::from_world_triangles(vec![tri]);
        assert_eq!(bvh.tri_count(), 1);
        let fast = bvh.ray_cast(Vec3::ZERO, Vec3::Z, 100.0).expect("hit");
        let brute = bvh
            .ray_cast_brute_force(Vec3::ZERO, Vec3::Z, 100.0)
            .expect("hit");
        assert!((fast - 5.0).abs() < 1e-4, "unexpected distance {fast}");
        assert!((fast - brute).abs() < 1e-6);
        assert_eq!(bvh.ray_cast(Vec3::ZERO, -Vec3::Z, 100.0), None);
    }

    /// A camera look point can stand exactly on a wall plane, and the reference counts that wall as
    /// hit whichever way the ray leaves it.
    #[test]
    fn a_ray_that_starts_on_a_surface_hits_it_at_zero_both_ways() {
        let plane = [
            Vec3::new(-84.0, -5.0, -20.0),
            Vec3::new(-84.0, 5.0, -20.0),
            Vec3::new(-84.0, 0.0, -10.0),
        ];
        let farther = plane.map(|p| p + Vec3::X * 0.4);
        let bvh = CollisionBvh::from_world_triangles(vec![plane, farther]);
        let on_the_plane = Vec3::new(-84.0, 0.5, -17.0);
        for dir in [Vec3::X, Vec3::NEG_X, Vec3::new(0.8, 0.6, 0.0)] {
            assert_eq!(bvh.ray_cast(on_the_plane, dir, 4.0), Some(0.0), "{dir}");
            assert_eq!(bvh.ray_cast_brute_force(on_the_plane, dir, 4.0), Some(0.0));
        }
        let past = on_the_plane - Vec3::X * 0.01;
        assert_eq!(bvh.ray_cast(past, Vec3::NEG_X, 4.0), None);
    }

    /// Only leaves after the first get a nonzero triangle-slice offset from
    /// `patch_leaf_offsets`, so more than `LEAF_THRESHOLD` triangles is the
    /// smallest build where dropping that patch mis-slices the reordered
    /// triangle array. Brute force reads the array directly, so it stays the
    /// oracle for what each ray should hit.
    #[test]
    fn multi_leaf_bvh_traversal_agrees_with_brute_force() {
        const GRID: usize = 8;
        const CELL_PITCH: f32 = 4.0;
        const NEAR_Z: f32 = 5.0;
        const MAX_T: f32 = 100.0;

        let mut triangles = Vec::new();
        for gx in 0..GRID {
            for gy in 0..GRID {
                let (cx, cy) = (gx as f32 * CELL_PITCH, gy as f32 * CELL_PITCH);
                let z = NEAR_Z + (gx + gy) as f32;
                triangles.push([
                    Vec3::new(cx - 1.0, cy - 1.0, z),
                    Vec3::new(cx + 1.0, cy - 1.0, z),
                    Vec3::new(cx, cy + 1.0, z),
                ]);
            }
        }
        assert!(
            triangles.len() > LEAF_THRESHOLD,
            "{} triangles fits in one leaf; no offsets get patched",
            triangles.len()
        );

        let bvh = CollisionBvh::from_world_triangles(triangles);
        assert!(bvh.nodes.len() > 1, "expected a split tree, not one leaf");

        let mut mismatches = Vec::new();
        for gx in 0..GRID {
            for gy in 0..GRID {
                let (cx, cy) = (gx as f32 * CELL_PITCH, gy as f32 * CELL_PITCH);
                let origin = Vec3::new(cx, cy, 0.0);
                let fast = bvh.ray_cast(origin, Vec3::Z, MAX_T);
                let brute = bvh.ray_cast_brute_force(origin, Vec3::Z, MAX_T);
                let expected = NEAR_Z + (gx + gy) as f32;
                if brute.is_none_or(|b| (b - expected).abs() > 1e-4) {
                    mismatches.push((gx, gy, fast, brute));
                    continue;
                }
                if fast.is_none_or(|f| (f - expected).abs() > 1e-4) {
                    mismatches.push((gx, gy, fast, brute));
                }
            }
        }
        assert!(
            mismatches.is_empty(),
            "{} of {} cell rays disagreed; first: {:?}",
            mismatches.len(),
            GRID * GRID,
            mismatches.first()
        );

        let off_grid = Vec3::new(-CELL_PITCH, -CELL_PITCH, 0.0);
        assert_eq!(bvh.ray_cast(off_grid, Vec3::Z, MAX_T), None);
        assert_eq!(bvh.ray_cast_brute_force(off_grid, Vec3::Z, MAX_T), None);
    }
}

#[cfg(test)]
mod plugin_tests {
    use super::super::AppPhase;
    use super::*;
    use bevy::state::app::StatesPlugin;
    use bevy::tasks::TaskPool;
    use kuluu_render::dat_mzb::MzbCollisionBlock;
    use std::time::{Duration, Instant};

    const BUILD_TIMEOUT: Duration = Duration::from_secs(30);

    fn floor_geometry() -> MzbCollisionGeometry {
        floor_of(1)
    }

    /// `triangles` copies of one floor triangle, stacked a yalm apart.
    fn floor_of(triangles: u32) -> MzbCollisionGeometry {
        let mut block = MzbCollisionBlock::default();
        block.positions = (0..triangles)
            .flat_map(|level| {
                let y = level as f32;
                [
                    Vec3::new(-10.0, y, -10.0),
                    Vec3::new(10.0, y, -10.0),
                    Vec3::new(-10.0, y, 10.0),
                ]
            })
            .collect();
        block.indices = (0..triangles * 3).collect();
        block.camera_skip = vec![false; triangles as usize];
        MzbCollisionGeometry::from_block(block)
    }

    fn app_in(phase: AppPhase) -> App {
        AsyncComputeTaskPool::get_or_init(TaskPool::new);
        let mut app = App::new();
        app.add_plugins(StatesPlugin)
            .init_resource::<Time>()
            .insert_state(phase)
            .add_plugins(ZoneCollisionBvhPlugin);
        app
    }

    /// Runs the quiet period out, which starts a build when the geometry changed.
    fn start_build(app: &mut App) {
        app.update();
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f32(BVH_REBUILD_QUIET_SECS + 1.0));
        app.update();
    }

    fn building(app: &App) -> bool {
        app.world()
            .resource::<ZoneCollisionBvhBuild>()
            .task
            .is_some()
    }

    /// Waits for the running build without a frame, so its result is not yet published.
    fn wait_for_build(app: &App) {
        let deadline = Instant::now() + BUILD_TIMEOUT;
        let build = app.world().resource::<ZoneCollisionBvhBuild>();
        let task = build.task.as_ref().expect("a running build");
        while !task.is_finished() {
            assert!(Instant::now() < deadline, "the zone BVH build hung");
            std::thread::yield_now();
        }
    }

    fn settle(app: &mut App) {
        start_build(app);
        if building(app) {
            wait_for_build(app);
            app.update();
        }
    }

    fn triangles(app: &App) -> Option<usize> {
        let bvh = app.world().resource::<ZoneCollisionBvh>().0.as_ref();
        bvh.map(CollisionBvh::tri_count)
    }

    fn built(app: &App) -> bool {
        app.world().resource::<ZoneCollisionBvh>().0.is_some()
    }

    #[test]
    fn the_bvh_stays_empty_without_a_geometry_provider() {
        let mut app = app_in(AppPhase::InGame);
        settle(&mut app);
        assert!(!built(&app));
    }

    #[test]
    fn leaving_the_game_retires_the_bvh_and_reentry_rebuilds_it() {
        let mut app = app_in(AppPhase::InGame);
        app.insert_resource(floor_geometry());
        settle(&mut app);
        assert!(built(&app));

        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::Connecting);
        app.update();
        assert!(!built(&app));
        // No rebuild while neither the game nor the launcher is active.
        *app.world_mut().resource_mut::<MzbCollisionGeometry>() = floor_geometry();
        settle(&mut app);
        assert!(!built(&app));

        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::InGame);
        app.update();
        *app.world_mut().resource_mut::<MzbCollisionGeometry>() = floor_geometry();
        settle(&mut app);
        assert!(built(&app));
    }

    /// A closed RID door box is camera geometry from both sides; opening the door drops it, closing
    /// it restores it, and leaving the game retires the set.
    #[test]
    fn closed_door_boxes_follow_the_door_state() {
        use super::super::walker::obstacles::tests::{
            dock_dat_with_flags, gate_entity, DOCK_POSITION, DOCK_SIZE,
        };
        use ffxi_proto::decode::animation;
        let mut app = app_in(AppPhase::InGame);
        app.insert_resource(ZoneDoors::from_dat(&dock_dat_with_flags(0.0, 0, 1.0, 0)))
            .init_resource::<SceneState>();
        let centre = kuluu_render::scene::mzb_to_bevy(kuluu_snapshot::Vec3 {
            x: DOCK_POSITION[0],
            y: DOCK_POSITION[1],
            z: DOCK_POSITION[2],
        });
        let hits_from_both_sides = |app: &App| {
            app.world()
                .resource::<CameraDoorBoxes>()
                .bvh()
                .is_some_and(|bvh| {
                    [Vec3::Z, Vec3::NEG_Z].into_iter().all(|dir| {
                        bvh.ray_cast(centre - dir * 2.0, dir, 4.0)
                            .is_some_and(|t| (t - (2.0 - DOCK_SIZE[2] * 0.5)).abs() < 1e-3)
                    })
                })
        };
        for state in [
            None,
            Some(animation::OPEN_DOOR),
            Some(animation::CLOSE_DOOR),
        ] {
            app.world_mut()
                .resource_mut::<SceneState>()
                .snapshot
                .entities = state.map(gate_entity).into_iter().collect();
            app.update();
            assert_eq!(
                hits_from_both_sides(&app),
                state != Some(animation::OPEN_DOOR),
                "door state {state:?}"
            );
        }
        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::Connecting);
        app.update();
        assert!(app.world().resource::<CameraDoorBoxes>().bvh().is_none());
    }

    /// The Selbina dock gate and the Manaclipper pier door carry the flag. Their closed box stops
    /// the walker and lets the camera through.
    #[test]
    fn the_camera_passes_a_closed_door_box_that_its_entry_flags() {
        use super::super::walker::obstacles::tests::{dock_dat_with_flags, CAMERA_PASSES};
        for flags in [0, CAMERA_PASSES] {
            let mut app = app_in(AppPhase::InGame);
            let doors = ZoneDoors::from_dat(&dock_dat_with_flags(0.0, 0, 1.0, flags));
            assert!(super::super::walker::obstacles::rid_door_closed(
                &doors.collision_rects()[0],
                &[]
            ));
            app.insert_resource(doors).init_resource::<SceneState>();
            app.update();
            let boxes = app.world().resource::<CameraDoorBoxes>();
            assert_eq!(boxes.bvh().is_some(), flags == 0, "flags {flags:#x}");
        }
    }

    #[test]
    fn a_finished_build_publishes_once() {
        let mut app = app_in(AppPhase::InGame);
        app.insert_resource(floor_geometry());
        start_build(&mut app);
        assert!(!built(&app), "the build does not publish on its own frame");
        wait_for_build(&app);
        app.update();
        assert!(built(&app));
        assert!(!building(&app));
        app.world_mut().resource_mut::<ZoneCollisionBvh>().0 = None;
        for _ in 0..3 {
            app.update();
        }
        assert!(!built(&app));
    }

    #[test]
    fn a_geometry_change_drops_a_finished_build_that_is_not_yet_published() {
        let mut app = app_in(AppPhase::InGame);
        app.insert_resource(floor_geometry());
        start_build(&mut app);
        wait_for_build(&app);
        app.insert_resource(floor_of(2));
        app.update();
        assert!(!building(&app));
        assert!(!built(&app), "the stale tree never publishes");
        settle(&mut app);
        assert_eq!(triangles(&app), Some(2));
    }

    #[test]
    fn the_previous_bvh_stays_until_the_new_one_lands() {
        let mut app = app_in(AppPhase::InGame);
        app.insert_resource(floor_geometry());
        settle(&mut app);
        app.insert_resource(floor_of(2));
        start_build(&mut app);
        assert_eq!(triangles(&app), Some(1));
        wait_for_build(&app);
        app.update();
        assert_eq!(triangles(&app), Some(2));
    }

    #[test]
    fn leaving_the_game_drops_a_running_build() {
        let mut app = app_in(AppPhase::InGame);
        app.insert_resource(floor_geometry());
        start_build(&mut app);
        assert!(building(&app));
        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::Connecting);
        app.update();
        assert!(!building(&app));
        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::InGame);
        app.update();
        app.update();
        assert!(!built(&app));
    }

    #[test]
    fn a_zone_with_no_triangles_publishes_none() {
        let mut app = app_in(AppPhase::InGame);
        app.insert_resource(floor_geometry());
        settle(&mut app);
        assert!(built(&app));
        app.insert_resource(floor_of(0));
        settle(&mut app);
        assert!(!built(&app));
        assert!(!building(&app));
    }

    #[test]
    fn the_launcher_builds_the_bvh_for_its_backdrop() {
        let mut app = app_in(AppPhase::Launcher);
        app.insert_resource(floor_geometry());
        settle(&mut app);
        assert!(built(&app));
    }
}
