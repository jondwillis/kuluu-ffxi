//! Terrain contact query specified by kuluu-next-0cy.1.1.
//!
//! Inputs use Bevy coordinates and authored face orientation. The kernel has no
//! guest layouts, ECS state, input ownership, or internal clock. Its registration
//! as the active terrain policy remains separate from query verification.

use super::door_contact;
use super::obstacles::DoorObstacle;
use super::reference_motion::{FALL_GROWTH_PER_SIXTIETH, STEADY_DT};
use bevy::math::{Vec2, Vec3};
use kuluu_render::dat_mzb::{MzbCollisionGeometry, TerrainContactFace};

const RADIUS: f32 = 0.5;
const DISTANCE_SQUARED_LIMIT: f32 = 0.249;
const WALL_NORMAL_Y: f32 = 0.708;
const MARCH_DISTANCE: f32 = 0.15;
const MAX_CANDIDATES: usize = 1020;
/// `tracing` target for one event per solver pass and per terrain frame, at `trace` level.
/// Enable with `RUST_LOG=info,kuluu_walker::contact=trace`.
pub const CONTACT_TRACE: &str = "kuluu_walker::contact";
/// Height a march-phase wall push may take back from a floor snap before the floor stops supporting.
const SNAP_LOSS: f32 = RADIUS;

#[derive(Clone, Copy, Debug)]
pub struct ContactFace {
    pub vertices: [Vec3; 3],
    pub normal: Vec3,
}

/// Supplies authored faces in contact order. `None` means geometry is unavailable.
pub trait ContactSource {
    fn candidates(&self, start_center: Vec3, end_center: Vec3) -> Option<Vec<ContactFace>>;

    /// [`Self::candidates`] with the closed doors' sections. A source without contact cells
    /// puts the sections of the near doors after its own faces.
    fn candidates_with_doors(
        &self,
        start_center: Vec3,
        end_center: Vec3,
        doors: &[DoorObstacle],
    ) -> Option<Vec<ContactFace>> {
        let mut faces = self.candidates(start_center, end_center)?;
        faces.extend(
            doors
                .iter()
                .filter(|door| door_contact::near(door, start_center, end_center))
                .filter_map(|door| door.section.as_ref())
                .flat_map(|section| section.faces.iter().copied()),
        );
        Some(faces)
    }

    /// Highest up-facing floor under the feet's column that lies at most `ceiling` above them.
    fn ground_below(&self, _feet: Vec3, _ceiling: f32) -> Option<f32> {
        None
    }

    /// Whether the frame-commit probe finds any face from `GATE_ABOVE` over the feet
    /// to `GATE_DEPTH` under them. A source without this probe always has ground.
    fn ground_gate(&self, _feet: Vec3) -> bool {
        true
    }
}

/// Height over the feet where the frame-commit ground probe starts.
pub const GATE_ABOVE: f32 = 0.5;
/// Depth under the feet that the frame-commit ground probe reaches.
/// The reference uses its own depths in zone 42 and zones 185-188; Kuluu uses this
/// default there too until those zones are surveyed (kuluu-next-0cy.16).
pub const GATE_DEPTH: f32 = 40.0;

impl ContactSource for MzbCollisionGeometry {
    fn ground_below(&self, feet: Vec3, ceiling: f32) -> Option<f32> {
        self.ground_raycast(Vec2::new(feet.x, feet.z), feet.y + ceiling)
    }

    fn ground_gate(&self, feet: Vec3) -> bool {
        self.terrain_ground_probe(feet, GATE_ABOVE, GATE_DEPTH)
            .is_some()
    }

    fn candidates(&self, start: Vec3, end: Vec3) -> Option<Vec<ContactFace>> {
        self.candidates_with_doors(start, end, &[])
    }

    fn candidates_with_doors(
        &self,
        start: Vec3,
        end: Vec3,
        doors: &[DoorObstacle],
    ) -> Option<Vec<ContactFace>> {
        self.terrain_contact_candidates_linked(start, end, contact_face, |grid, cell, faces| {
            faces.extend(
                doors
                    .iter()
                    .filter_map(|door| door.section.as_ref())
                    .filter(|section| section.touches(start, end) && section.covers(grid, cell))
                    .flat_map(|section| section.faces.iter().copied()),
            );
        })
    }
}

fn contact_face(face: &TerrainContactFace) -> ContactFace {
    let mut vertices = face.vertices;
    if face.reverse_winding {
        vertices.swap(1, 2);
    }
    ContactFace {
        vertices,
        normal: face.normal,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContactStatus {
    Resolved,
    CorrectionFailed,
    GeometryUnavailable,
    InvalidInput,
}

#[derive(Clone, Copy, Debug)]
pub struct ContactResult {
    pub feet: Vec3,
    pub grounded: bool,
    pub touched_wall: bool,
    pub status: ContactStatus,
}

struct Pass {
    output: Vec3,
    wall: bool,
    floor: bool,
    grounded: bool,
    touched_wall: bool,
    wall_distance: f32,
    floor_distance: f32,
    /// Face normal and push length of the wall correction that won this pass.
    wall_normal: Vec3,
    wall_push: f32,
}

impl Pass {
    fn reset_distances(&mut self) {
        self.wall_distance = 9_999_999.0;
        self.floor_distance = 9_999_999.0;
    }

    /// Bevy coordinates. `normal` and `push` are zero when the pass hit no wall.
    fn trace(&self, phase: &'static str, pass: usize, point: Vec3) {
        let (normal, push) = if self.wall {
            (self.wall_normal, self.wall_push)
        } else {
            (Vec3::ZERO, 0.0)
        };
        tracing::trace!(
            target: CONTACT_TRACE,
            phase,
            pass,
            wall = self.wall,
            nx = normal.x,
            ny = normal.y,
            nz = normal.z,
            push,
            from_x = point.x,
            from_y = point.y,
            from_z = point.z,
            x = self.output.x,
            y = self.output.y,
            z = self.output.z,
        );
    }
}

fn contains_projection(face: ContactFace, point: Vec3) -> bool {
    (0..3).all(|edge| {
        let start = face.vertices[edge];
        let end = face.vertices[(edge + 1) % 3];
        let signs = (end - start).cross(point - start) * face.normal;
        signs.cmple(Vec3::splat(0.0001)).all()
    })
}

fn edge_intersects(start: Vec3, end: Vec3, center: Vec3) -> bool {
    let edge = end - start;
    let length = edge.length();
    if length == 0.0 {
        return false;
    }
    let offset = center - start;
    let along = offset.dot(edge / length);
    along >= 0.0 && along <= length && offset.length_squared() - along * along <= RADIUS * RADIUS
}

fn correct(face: ContactFace, point: Vec3, direction: Option<Vec3>, pass: &mut Pass) {
    if direction.is_some_and(|direction| face.normal.dot(direction) > 0.0) {
        return;
    }
    let normal_length = face.normal.length_squared();
    if normal_length == 0.0 {
        return;
    }
    let normal = face.normal.as_dvec3();
    let projection = (point.as_dvec3()
        + normal
            * ((face.vertices[0].as_dvec3() - point.as_dvec3()).dot(normal)
                / normal.length_squared()))
    .as_vec3();
    if !contains_projection(face, projection)
        && !(0..3)
            .any(|edge| edge_intersects(face.vertices[edge], face.vertices[(edge + 1) % 3], point))
    {
        return;
    }
    let distance = (projection - point).length_squared();
    if distance > DISTANCE_SQUARED_LIMIT {
        return;
    }
    if face.normal.y.abs() <= WALL_NORMAL_Y {
        if pass.wall_distance <= distance
            || face
                .vertices
                .iter()
                .all(|vertex| vertex.y <= point.y + 0.002)
        {
            return;
        }
        let away = point - projection;
        let length = away.length();
        if length == 0.0 {
            return;
        }
        let away = away / length;
        if away.dot(face.normal) < 0.0 {
            return;
        }
        let push = (RADIUS * RADIUS - distance).sqrt();
        let pushed = point + away * push * Vec3::new(1.0, 0.2, 1.0);
        // A wall push is built from the unsnapped march point, so it discards the floor snap made
        // earlier in the pass. A large discarded snap leaves the feet well below the floor.
        if direction.is_some() && pass.floor && pass.output.y - pushed.y > SNAP_LOSS {
            pass.grounded = false;
        }
        pass.output = pushed;
        pass.wall = true;
        pass.touched_wall = true;
        pass.wall_distance = distance;
        pass.wall_normal = face.normal;
        pass.wall_push = push;
    } else {
        if pass.floor_distance <= distance
            || face.vertices.iter().all(|vertex| vertex.y >= point.y + 0.3)
        {
            return;
        }
        if face.normal.y > 0.0 {
            pass.grounded = true;
            pass.floor = true;
            pass.output.y = projection.y + RADIUS;
        }
        pass.floor_distance = distance;
    }
}

/// Movement coordinates retain their stored precision, including the origin
/// round trip. Boundary contacts can select another face if this is simplified.
struct MovementRay {
    origin: Vec3,
    right: Vec3,
    up: Vec3,
    direction: Vec3,
    length: f32,
}

impl MovementRay {
    fn new(start: Vec3, end: Vec3) -> Self {
        let delta = end - start;
        let precise_direction = delta.as_dvec3().normalize();
        let direction = precise_direction.as_vec3();
        let raw_right = if delta.x == 0.0 && delta.z == 0.0 {
            Vec3::X
        } else {
            Vec3::new(delta.z, 0.0, -delta.x)
        };
        let right_scale = (1.0 / raw_right.as_dvec3().length()) as f32;
        let right = raw_right * right_scale;
        let mut direction_for_up = direction.as_dvec3();
        direction_for_up.z = precise_direction.z;
        let mut right_for_up = right.as_dvec3();
        right_for_up.z = raw_right.z as f64 * right_scale as f64;
        let up = direction_for_up.cross(right_for_up).as_vec3();
        let translation =
            [right, up, direction].map(|axis| -axis.as_dvec3().dot(start.as_dvec3()) as f32);
        let origin = (-(right.as_dvec3() * translation[0] as f64
            + up.as_dvec3() * translation[1] as f64
            + direction.as_dvec3() * translation[2] as f64))
            .as_vec3();
        Self {
            origin,
            right,
            up,
            direction,
            length: delta.as_dvec3().length() as f32,
        }
    }

    fn point(&self, distance: f32) -> Vec3 {
        (self.origin.as_dvec3() + self.direction.as_dvec3() * distance as f64).as_vec3()
    }

    fn intersects(&self, face: ContactFace, start: Vec3) -> bool {
        [
            (self.right, -RADIUS, RADIUS),
            (self.up, -RADIUS, RADIUS),
            (self.direction, -RADIUS, self.length + RADIUS),
        ]
        .into_iter()
        .all(|(axis, low, high)| {
            let mut minimum = f32::INFINITY;
            let mut maximum = f32::NEG_INFINITY;
            for vertex in face.vertices {
                let projected = (vertex - start).dot(axis);
                minimum = minimum.min(projected);
                maximum = maximum.max(projected);
            }
            minimum < high && maximum > low
        })
    }
}

fn segment(source: &impl ContactSource, feet: Vec3, requested: Vec3) -> ContactResult {
    let start = feet + Vec3::Y * RADIUS;
    let mut end = requested + Vec3::Y * RADIUS;
    if start.y == end.y {
        end.y -= 0.001;
    }
    let ray = MovementRay::new(start, end);
    let length = ray.length;
    let direction = ray.direction;
    let Some(faces) = source.candidates(start, end) else {
        return ContactResult {
            feet,
            grounded: false,
            touched_wall: false,
            status: ContactStatus::GeometryUnavailable,
        };
    };
    let faces: Vec<_> = faces
        .into_iter()
        .filter(|face| ray.intersects(*face, start))
        .take(MAX_CANDIDATES)
        .collect();
    let mut pass = Pass {
        output: start,
        wall: false,
        floor: false,
        grounded: false,
        touched_wall: false,
        wall_distance: 0.0,
        floor_distance: 0.0,
        wall_normal: Vec3::ZERO,
        wall_push: 0.0,
    };
    let mut progress = 0.0f32;
    let mut samples = 0usize;
    loop {
        let point = ray.point(progress);
        pass.output.x = point.x;
        pass.output.z = point.z;
        if !pass.floor {
            pass.output.y = point.y;
        }
        pass.reset_distances();
        for &face in &faces {
            correct(face, point, Some(direction), &mut pass);
        }
        if progress >= length || pass.wall {
            pass.trace("march", samples, point);
            break;
        }
        progress = (progress + MARCH_DISTANCE).min(length);
        samples += 1;
    }
    for correction in 1..=4 {
        pass.wall = false;
        pass.floor = false;
        pass.reset_distances();
        let point = pass.output;
        for &face in &faces {
            correct(face, point, None, &mut pass);
        }
        pass.trace("correct", correction, point);
        if !pass.wall && !pass.floor {
            return ContactResult {
                feet: pass.output - Vec3::Y * RADIUS,
                grounded: pass.grounded,
                touched_wall: pass.touched_wall,
                status: ContactStatus::Resolved,
            };
        }
    }
    ContactResult {
        feet,
        grounded: pass.grounded,
        touched_wall: pass.touched_wall,
        status: ContactStatus::CorrectionFailed,
    }
}

/// Fall updates [`edge_rest`] and [`frame_rest`] run: enough for the longest drop the ground
/// seed reaches.
const EDGE_REST_UPDATES: usize = 64;

/// Where the fall of an arrival stops on a floor edge beside its column, above the column floor
/// `floor`. `None` when the fall reaches `floor`.
///
/// The reference drops the body from the sent point with its contact sphere, one gravity step
/// each update, so an edge within the sphere's reach holds it. At the Selbina dock (zone 248) it
/// rests on the dock height up to 0.45 yalms outside the planks, over the water.
/// A rest within [`RADIUS`] of `floor` is left to [`settle_placement`].
pub fn edge_rest(source: &impl ContactSource, arrival: Vec3, floor: f32) -> Option<Vec3> {
    let clear = floor + RADIUS;
    let mut feet = resolve_contact(source, arrival, arrival).feet;
    let mut step = 0.0f32;
    for _ in 0..EDGE_REST_UPDATES {
        if feet.y <= clear {
            break;
        }
        step = (step + FALL_GROWTH_PER_SIXTIETH * STEADY_DT).min(1.0);
        let fallen = resolve_contact(source, feet, feet - Vec3::Y * step);
        if fallen.status != ContactStatus::Resolved {
            break;
        }
        feet = fallen.feet;
        if fallen.grounded {
            return (feet.y > clear).then_some(feet);
        }
    }
    None
}

/// Where a floor edge beside the column of `arrival` holds a body put there: the first gravity
/// step lands on the edge, at the arrival height. `None` when the body falls or is lifted.
///
/// The actor frame of the reference is that step. With no face under the feet it puts the body
/// back at the height it had, so the body stays either way
/// (docs/charts/zone-arrival-floor.md, "A placement beside a floor edge").
pub fn edge_hold(source: &impl ContactSource, arrival: Vec3) -> Option<Vec3> {
    let step = FALL_GROWTH_PER_SIXTIETH * STEADY_DT;
    let level = resolve_contact(source, arrival, arrival).feet;
    let fallen = resolve_contact(source, level, level - Vec3::Y * step);
    (fallen.status == ContactStatus::Resolved
        && fallen.grounded
        && (fallen.feet.y - arrival.y).abs() <= step)
        .then_some(fallen.feet)
}

/// Where the actor frames of the reference leave a body put at `arrival`. Each frame solves the
/// standing sphere and then one gravity step, until a floor holds the body. A wall below the
/// arrival, or beside the point the first push reaches, pushes in a later frame. `None` where a
/// frame finds no ground under the body, or no floor holds it.
fn frame_rest(source: &impl ContactSource, arrival: Vec3) -> Option<Vec3> {
    let mut feet = arrival;
    let mut step = 0.0f32;
    for _ in 0..EDGE_REST_UPDATES {
        let level = resolve_contact(source, feet, feet);
        step = (step + FALL_GROWTH_PER_SIXTIETH * STEADY_DT).min(1.0);
        let fallen = resolve_contact(source, level.feet, level.feet - Vec3::Y * step);
        if level.status != ContactStatus::Resolved
            || fallen.status != ContactStatus::Resolved
            || !source.ground_gate(fallen.feet)
        {
            return None;
        }
        feet = fallen.feet;
        if fallen.grounded {
            return Some(feet);
        }
    }
    None
}

/// Where a placement settles from its arrival height, over the column floor `floor`: the rest
/// of the actor frames (docs/charts/zone-arrival-floor.md, "A placement on the corner of a
/// pillar"). A rest more than [`RADIUS`] under `floor` leaves support that the collision faces
/// do not hold, such as a lift deck, so [`settle_on_floor`] places that body.
pub fn settle_placement(source: &impl ContactSource, arrival: Vec3, floor: f32) -> Vec3 {
    frame_rest(source, arrival)
        .filter(|rest| rest.y >= floor - RADIUS)
        .unwrap_or_else(|| settle_on_floor(source, arrival, floor))
}

/// The wall push at the arrival height, then the descent onto `floor`. A push at floor height
/// alone misses the walls above the arrival floor.
pub fn settle_on_floor(source: &impl ContactSource, arrival: Vec3, floor: f32) -> Vec3 {
    let pushed = resolve_contact(source, arrival, arrival).feet;
    let below = Vec3::new(pushed.x, floor, pushed.z);
    let landed = resolve_contact(source, pushed, below).feet;
    Vec3::new(landed.x, floor, landed.z)
}

/// Resolve one requested displacement, including long-segment subdivision.
pub fn resolve_contact(source: &impl ContactSource, feet: Vec3, requested: Vec3) -> ContactResult {
    if !feet.is_finite() || !requested.is_finite() {
        return ContactResult {
            feet,
            grounded: false,
            touched_wall: false,
            status: ContactStatus::InvalidInput,
        };
    }
    let delta = requested - feet;
    let count = 1 + (Vec2::new(delta.x, delta.z).length() * 0.25) as u32;
    if count < 2 {
        return segment(source, feet, requested);
    }
    let fraction = 1.0 / count as f32;
    let step = delta * fraction;
    let mut progress = fraction;
    let mut start = feet;
    while progress < 1.0 {
        let end = start + step;
        let result = segment(source, start, end);
        if result.grounded || result.status == ContactStatus::GeometryUnavailable {
            return result;
        }
        start = end;
        progress += fraction;
    }
    segment(source, start, requested)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view_native::walker::door_contact::GeometryWithDoors;
    use crate::view_native::walker::obstacles::rid_obstacle;
    use kuluu_render::dat_mzb::{
        build_collision_geometry, load_mzb_placed, MzbInstance, MzbSubMesh, ZONE_SLOT_SUB_AREA,
    };
    use sha2::{Digest, Sha256};

    struct Faces(Vec<ContactFace>);
    impl ContactSource for Faces {
        fn candidates(&self, _: Vec3, _: Vec3) -> Option<Vec<ContactFace>> {
            Some(self.0.clone())
        }
    }

    fn floor(height: f32) -> Faces {
        Faces(vec![ContactFace {
            vertices: [
                Vec3::new(-20.0, height, -20.0),
                Vec3::new(20.0, height, -20.0),
                Vec3::new(0.0, height, 20.0),
            ],
            normal: Vec3::Y,
        }])
    }

    #[test]
    fn a_downward_ground_probe_returns_the_authored_floor() {
        let result = resolve_contact(&floor(0.0), Vec3::ZERO, Vec3::NEG_Y * 0.08166667);
        assert!(result.grounded);
        assert_eq!(result.status, ContactStatus::Resolved);
        assert!(result.feet.length() < 1e-6);
    }

    #[test]
    fn no_faces_preserve_the_request_and_report_no_support() {
        let requested = Vec3::new(0.1, -0.2, 0.3);
        let result = resolve_contact(&Faces(vec![]), Vec3::ZERO, requested);
        assert!(!result.grounded);
        assert!(result.feet.distance(requested) < 1e-6);
    }

    #[derive(Clone, Default)]
    struct Captured(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);

    impl std::io::Write for Captured {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn a_wall_hit_traces_its_face_normal_push_and_pass() {
        let wall = Faces(vec![ContactFace {
            vertices: [
                Vec3::new(0.6, -1.0, -2.0),
                Vec3::new(0.6, 2.0, -2.0),
                Vec3::new(0.6, 0.5, 2.0),
            ],
            normal: Vec3::NEG_X,
        }]);
        let captured = Captured::default();
        let writer = captured.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_env_filter(format!("{CONTACT_TRACE}=trace"))
            .with_ansi(false)
            .with_writer(move || writer.clone())
            .finish();
        // With one live subscriber, tracing lets the first thread to reach a
        // callsite decide whether it is enabled. A second one makes it ask all.
        let _second = tracing::Dispatch::new(tracing::subscriber::NoSubscriber::new());
        let result = tracing::subscriber::with_default(subscriber, || {
            std::thread::scope(|scope| {
                scope.spawn(|| resolve_contact(&wall, Vec3::ZERO, Vec3::X * 0.17));
            });
            resolve_contact(&wall, Vec3::ZERO, Vec3::X * 0.17)
        });
        assert!(result.touched_wall);
        let text = String::from_utf8(captured.0.lock().unwrap().clone()).unwrap();
        for field in [
            "phase=\"march\"",
            "phase=\"correct\"",
            "wall=true",
            "nx=-1.0",
            "push=",
            "pass=1",
        ] {
            assert!(text.contains(field), "{field}: {text}");
        }
    }

    #[test]
    fn invalid_input_cannot_start_an_unbounded_march() {
        let result = resolve_contact(&floor(0.0), Vec3::ZERO, Vec3::NAN);
        assert_eq!(result.status, ContactStatus::InvalidInput);
        assert_eq!(result.feet, Vec3::ZERO);
    }

    fn low_riser(x: f32) -> ContactFace {
        ContactFace {
            vertices: [
                Vec3::new(x, -1.0, -1.0),
                Vec3::new(x, 0.2, -1.0),
                Vec3::new(x, 0.2, 1.0),
            ],
            normal: Vec3::NEG_X,
        }
    }

    #[test]
    fn candidate_limit_applies_after_prism_filtering_in_source_order() {
        let start = Vec3::new(-0.1, 0.0, 0.0);
        let requested = start - Vec3::Y * 0.1;
        let ground = floor(0.0).0[0];
        let mut faces = vec![low_riser(0.0); MAX_CANDIDATES];
        faces.push(ground);
        assert!(!resolve_contact(&Faces(faces.clone()), start, requested).grounded);
        faces.remove(0);
        assert!(resolve_contact(&Faces(faces), start, requested).grounded);

        let mut outside = vec![low_riser(100.0); MAX_CANDIDATES];
        outside.push(ground);
        assert!(resolve_contact(&Faces(outside), start, requested).grounded);
    }

    fn install_geometry(zone: u16) -> Option<MzbCollisionGeometry> {
        let root = ffxi_dat::archive::open_test_install()?.with_overlays(vec![]);
        bevy::tasks::AsyncComputeTaskPool::get_or_init(bevy::tasks::TaskPool::new);
        let file_id = ffxi_dat::zone_dat::zone_id_to_mzb_file_id(zone).unwrap();
        let (meshes, instances) = load_mzb_placed(&root, file_id, None).unwrap();
        Some(MzbCollisionGeometry::from_block(build_collision_geometry(
            &meshes,
            &instances,
            Some(file_id),
        )))
    }

    /// The curb beside Mystrix in Southern San d'Oria, in Bevy space: the shop floor, the riser
    /// that ends it, the sloped rim on the riser, the wall over the rim and a beam overhead.
    fn curb() -> Faces {
        const NEAR: f32 = -52.0;
        const FAR: f32 = -60.0;
        let slope = std::f32::consts::FRAC_1_SQRT_2;
        let faces = [
            ((104.0, -4.0), (107.8, -4.0), Vec3::Y),
            ((107.8, -4.0), (107.8, -3.0), Vec3::NEG_X),
            ((107.8, -3.0), (108.0, -2.8), Vec3::new(-slope, slope, 0.0)),
            ((108.0, -2.8), (108.0, -0.8), Vec3::NEG_X),
            ((104.0, 2.8), (108.0, 2.8), Vec3::Y),
        ]
        .into_iter()
        .flat_map(|((x0, y0), (x1, y1), normal)| {
            let quad = [
                Vec3::new(x0, y0, FAR),
                Vec3::new(x1, y1, FAR),
                Vec3::new(x1, y1, NEAR),
                Vec3::new(x0, y0, NEAR),
            ];
            [[0, 1, 2], [0, 2, 3]].map(|corners| {
                let vertices = corners.map(|corner: usize| quad[corner]);
                ContactFace { vertices, normal }
            })
        });
        Faces(faces.collect())
    }

    #[test]
    fn a_floor_edge_holds_a_body_put_beside_it_at_the_floor_height() {
        let held = edge_hold(&curb(), Vec3::new(108.0, -4.0, -56.0)).expect("the floor edge");
        assert!(
            held.distance(Vec3::new(108.0, -4.0, -56.0)) < 1e-3,
            "{held}"
        );
        for (name, arrival) in [
            ("past the reach of the edge", Vec3::new(109.0, -4.0, -56.0)),
            ("on the rim, over the edge", Vec3::new(108.0, -2.8, -56.0)),
            ("under the floor", Vec3::new(106.0, -4.6, -56.0)),
        ] {
            assert_eq!(edge_hold(&curb(), arrival), None, "{name}");
        }
    }

    /// Zone 230 at the two points of the Mystrix trial. The column of the second has only the
    /// curb rim and the beam over the sent point.
    #[test]
    fn real_dat_the_mystrix_curb_holds_a_placement_at_the_shop_floor() {
        const SHOP_FLOOR: f32 = 4.0;
        let Some(geometry) = install_geometry(230) else {
            return;
        };
        let floor = |x: f32| geometry.ground_seed_wire_z(x, 56.0, SHOP_FLOOR).unwrap();
        assert!((floor(107.2) - SHOP_FLOOR).abs() < 1e-3);
        assert!((floor(108.0) - 2.8).abs() < 1e-3, "{}", floor(108.0));
        for y in [56.0, 57.0] {
            let arrival = Vec3::new(108.0, -SHOP_FLOOR, -y);
            let held = edge_hold(&geometry, arrival).expect("the floor edge");
            assert!(held.distance(arrival) < 1e-2, "{held}");
        }
    }

    /// Promyvion - Dem at `!pos 234 17 -104 18`: the ground drawn there has no collision, and the
    /// nearest collision face is 59 yalms away.
    #[test]
    fn real_dat_the_promyvion_dem_light_stands_over_no_collision() {
        let Some(geometry) = install_geometry(18) else {
            return;
        };
        assert_eq!(
            geometry.ground_seed_resolution(234.0, -104.0, 17.0),
            kuluu_render::dat_mzb::SeedResolution::Unresolved
        );
        assert!(!geometry.ground_gate(Vec3::new(234.0, -17.0, 104.0)));
    }

    /// `!pos x 0 z` in Southern San d'Oria beside the corner of a stone pillar, with the
    /// reference's rest. A start on the faces or behind them stays; one a little on the open side
    /// is pushed out, and a second time when the first push leaves it under a step.
    #[test]
    fn real_dat_a_pillar_corner_pushes_a_placement_where_the_reference_does() {
        const SENT_HEIGHT: f32 = 0.0;
        const FLOOR_HEIGHT: f32 = 2.1;
        const TOLERANCE: f32 = 0.005;
        let Some(geometry) = install_geometry(230) else {
            return;
        };
        for (x, z, rest_x, rest_z, height) in [
            (-40.0, 0.0, -40.0, 0.0, Some(1.641)),
            (-40.001, 0.0, -40.001, 0.0, None),
            (-40.0, 2.0, -40.0, 2.0, None),
            (-39.999, 0.0, -39.6454, -0.7071, Some(1.751)),
            (-40.0, -0.001, -39.6465, -0.7071, Some(1.751)),
            (-39.998, -0.002, -39.498, -0.002, Some(1.641)),
            (-39.99, 0.01, -39.4901, 0.01, Some(1.638)),
        ] {
            let floor = geometry
                .ground_seed_wire_z(x, z, SENT_HEIGHT)
                .unwrap_or(FLOOR_HEIGHT);
            let rest = settle_placement(&geometry, Vec3::new(x, -SENT_HEIGHT, -z), -floor);
            assert!(
                Vec2::new(rest.x - rest_x, rest.z + rest_z).length() < TOLERANCE,
                "({x}, {z}) rests at {rest}"
            );
            if let Some(height) = height {
                assert!((rest.y + height).abs() < TOLERANCE, "({x}, {z}): {rest}");
            }
        }
    }

    /// The three points over the water at the Selbina dock where the reference rests at wire
    /// height -2.1 after an arrival sent to -2.39. The second stands on the planks.
    #[test]
    fn real_dat_selbina_dock_arrivals_rest_at_dock_height() {
        const DOCK: f32 = 2.1;
        const SENT: f32 = 2.39;
        let Some(geometry) = install_geometry(248) else {
            return;
        };
        for (x, y, beside_planks) in [(8.0, -63.0, true), (8.0, -70.0, false), (20.0, -63.0, true)]
        {
            let floor = -geometry.ground_seed_wire_z(x, y, -SENT).unwrap();
            let arrival = Vec3::new(x, SENT, -y);
            let caught = edge_rest(&geometry, arrival, floor);
            assert_eq!(caught.is_some(), beside_planks, "({x}, {y}) floor {floor}");
            let rest = caught.unwrap_or_else(|| settle_placement(&geometry, arrival, floor));
            assert!(
                rest.distance(Vec3::new(x, DOCK, -y)) < 1e-2,
                "({x}, {y}) rests at {rest}"
            );
        }
    }

    #[test]
    fn real_dat_matches_recorded_reference_contact_queries() {
        let fixture: serde_json::Value =
            serde_json::from_str(include_str!("../testdata/reference_terrain_contact.json"))
                .unwrap();
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let root = root.with_overlays(vec![]);
        let file_id = fixture["dat_file_id"].as_u64().unwrap() as u32;
        let bytes = std::fs::read(root.resolve(file_id).unwrap().path_under(&root)).unwrap();
        let digest: String = Sha256::digest(&bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        if digest != fixture["asset_sha256"].as_str().unwrap() {
            eprintln!("SKIP reference-contact fixture: installed DAT hash differs ({digest})");
            return;
        }
        bevy::tasks::AsyncComputeTaskPool::get_or_init(bevy::tasks::TaskPool::new);
        let (meshes, instances) = load_mzb_placed(&root, file_id, None).unwrap();
        let geometry = MzbCollisionGeometry::from_block(build_collision_geometry(
            &meshes,
            &instances,
            Some(file_id),
        ));
        let vector = |value: &serde_json::Value| {
            Vec3::new(
                value[0].as_f64().unwrap() as f32,
                value[1].as_f64().unwrap() as f32,
                value[2].as_f64().unwrap() as f32,
            )
        };
        let tolerance = fixture["tolerance_yalms"].as_f64().unwrap() as f32;
        let mut maximum_error = 0.0f32;
        for case in fixture["cases"].as_array().unwrap() {
            let result = resolve_contact(
                &geometry,
                vector(&case["start"]),
                vector(&case["requested"]),
            );
            assert!(
                matches!(
                    result.status,
                    ContactStatus::Resolved | ContactStatus::CorrectionFailed
                ),
                "{}: geometry or input unavailable",
                case["name"]
            );
            assert_eq!(
                result.grounded,
                case["grounded"].as_bool().unwrap(),
                "{}",
                case["name"]
            );
            if let Some(failed) = case["correction_failed"].as_bool() {
                assert_eq!(
                    result.status == ContactStatus::CorrectionFailed,
                    failed,
                    "{}",
                    case["name"]
                );
            }
            let error = result.feet.distance(vector(&case["expected"]));
            maximum_error = maximum_error.max(error);
            assert!(
                error <= tolerance,
                "{}: error={error}, result={result:?}",
                case["name"]
            );
        }
        eprintln!(
            "{} reference contact cases: maximum error {maximum_error} yalms",
            fixture["cases"].as_array().unwrap().len()
        );
        for trace in fixture["traces"].as_array().unwrap() {
            let positions = trace["positions"].as_array().unwrap();
            let mut position = vector(&positions[0]);
            let mut motion = super::super::reference_motion::ReferenceMotion::default();
            for pair in positions.windows(2) {
                let before = vector(&pair[0]);
                let expected = vector(&pair[1]);
                let request = Vec3::new(expected.x - before.x, 0.0, expected.z - before.z);
                position = motion.advance(&geometry, position, request, 1.0 / 30.0).0;
                assert!(
                    position.distance(expected) <= tolerance,
                    "{}: position={position:?}, expected={expected:?}",
                    trace["name"]
                );
            }
        }
    }

    fn json_vector(value: &serde_json::Value) -> Vec3 {
        Vec3::new(
            value[0].as_f64().unwrap() as f32,
            value[1].as_f64().unwrap() as f32,
            value[2].as_f64().unwrap() as f32,
        )
    }

    /// One MZB file's collision, or `None` when the installed file differs from the recorded one.
    fn recorded_block(
        root: &ffxi_dat::DatRoot,
        fixture: &serde_json::Value,
        file_id: u32,
    ) -> Option<(Vec<u8>, Vec<MzbSubMesh>, Vec<MzbInstance>)> {
        let bytes = std::fs::read(root.resolve(file_id).unwrap().path_under(root)).unwrap();
        let digest: String = Sha256::digest(&bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        if digest
            != fixture["asset_sha256"][file_id.to_string()]
                .as_str()
                .unwrap()
        {
            eprintln!("SKIP linked-contact case: DAT {file_id} hash differs ({digest})");
            return None;
        }
        let (meshes, instances) = load_mzb_placed(root, file_id, None).unwrap();
        Some((bytes, meshes, instances))
    }

    /// The interior grid's column or row at a main grid's. The grids share their centre,
    /// and either can be the larger one.
    fn interior_index(main: u16, main_size: u16, own_size: u16) -> u16 {
        let offset = (i32::from(main_size) - i32::from(own_size)) / 2;
        u16::try_from(i32::from(main) - offset).unwrap()
    }

    /// The contact face of triangle `triangle` of the `pair`-th object of `cell`.
    fn mesh_face(
        meshes: &[MzbSubMesh],
        instances: &[MzbInstance],
        cell: (u16, u16),
        pair: usize,
        triangle: usize,
    ) -> ContactFace {
        let instance = instances
            .iter()
            .filter(|instance| instance.contact.is_some_and(|c| c.source_cell == cell))
            .nth(pair)
            .unwrap();
        let contact = instance.contact.unwrap();
        let mesh = &meshes[instance.submesh_idx];
        let mut vertices: [Vec3; 3] = std::array::from_fn(|corner| {
            let index = mesh.indices[triangle * 3 + corner] as usize;
            contact
                .world_transform
                .transform_point3(Vec3::from_array(mesh.positions[index]))
        });
        if contact.reverse_winding {
            vertices.swap(1, 2);
        }
        ContactFace {
            vertices,
            normal: contact.normal_transform * Vec3::from_array(mesh.tri_normal[triangle]),
        }
    }

    /// Queries over cells with linked door and interior sections. The fixture's `route` says
    /// which cases were observed live and which follow from static reading of the reference.
    #[test]
    fn real_dat_matches_recorded_reference_contact_queries_over_linked_sections() {
        let fixture: serde_json::Value =
            serde_json::from_str(include_str!("../testdata/reference_linked_contact.json"))
                .unwrap();
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let root = root.with_overlays(vec![]);
        bevy::tasks::AsyncComputeTaskPool::get_or_init(bevy::tasks::TaskPool::new);
        let tolerance = fixture["tolerance_yalms"].as_f64().unwrap() as f32;
        let mut differences = Vec::new();
        for case in fixture["cases"].as_array().unwrap() {
            let name = case["name"].as_str().unwrap();
            let zone = case["zone"].as_u64().unwrap() as u16;
            let file_id = ffxi_dat::zone_dat::zone_id_to_mzb_file_id(zone).unwrap();
            let Some((bytes, meshes, instances)) = recorded_block(&root, &fixture, file_id) else {
                continue;
            };
            let mut geometry = MzbCollisionGeometry::from_block(build_collision_geometry(
                &meshes,
                &instances,
                Some(file_id),
            ));
            let grid = instances.iter().find_map(|i| i.contact).unwrap().grid;
            let interior = match case["interior"].as_u64() {
                Some(id) => {
                    let id = id as u32;
                    let file_id = ffxi_dat::sub_area::sub_area_file_id(id);
                    let Some((_, meshes, instances)) = recorded_block(&root, &fixture, file_id)
                    else {
                        continue;
                    };
                    geometry.set_block(
                        ZONE_SLOT_SUB_AREA,
                        build_collision_geometry(&meshes, &instances, Some(file_id)),
                    );
                    geometry.set_suppressed(Some(id));
                    Some((meshes, instances))
                }
                None => None,
            };
            let open = case["door"].as_str().unwrap().strip_suffix(" open");
            let doors: Vec<_> = ffxi_dat::zone_interaction::from_dat(&bytes)
                .unwrap()
                .iter()
                .filter(|rect| rect.is_door())
                .filter(|rect| {
                    open.is_none_or(|name| {
                        rect.source_id.0 != ffxi_dat::datid::DatId::from_str(name).0
                    })
                })
                .map(rid_obstacle)
                .collect();
            let source = GeometryWithDoors {
                geom: &geometry,
                doors: &doors,
            };

            let start = json_vector(&case["start"]);
            let requested = json_vector(&case["requested"]);
            // The recorded lists take the two points as sphere centres; the recorded
            // resolved positions take the same points as feet.
            let ray = MovementRay::new(start, requested);
            let actual: Vec<_> = source
                .candidates(start, requested)
                .unwrap()
                .into_iter()
                .filter(|face| ray.intersects(*face, start))
                .map(|face| (face.vertices, face.normal))
                .collect();

            let mut expected = Vec::new();
            for entry in case["candidates"].as_array().unwrap() {
                let (column, row) = entry[0].as_str().unwrap().split_once(',').unwrap();
                let cell: (u16, u16) = (column.parse().unwrap(), row.parse().unwrap());
                let pair = entry[3].as_u64().unwrap() as usize;
                for triangle in entry[5].as_array().unwrap() {
                    let triangle = triangle.as_u64().unwrap() as usize;
                    let face = match entry[2].as_str().unwrap() {
                        "main" => mesh_face(&meshes, &instances, cell, pair, triangle),
                        "area" => {
                            let (meshes, instances) = interior.as_ref().unwrap();
                            let own = instances.iter().find_map(|i| i.contact).unwrap().grid;
                            let cell = (
                                interior_index(cell.0, grid.width, own.width),
                                interior_index(cell.1, grid.depth, own.depth),
                            );
                            mesh_face(meshes, instances, cell, pair, triangle)
                        }
                        _ => {
                            // Every recorded door entry is its cell's first door.
                            assert_eq!(entry[1].as_u64(), Some(1), "{name}");
                            doors
                                .iter()
                                .filter_map(|door| door.section.as_ref())
                                .find(|section| {
                                    section.touches(start, requested) && section.covers(grid, cell)
                                })
                                .unwrap()
                                .faces[triangle]
                        }
                    };
                    expected.push((face.vertices, face.normal));
                }
            }
            assert_eq!(
                expected.len() as u64,
                case["candidate_count"].as_u64().unwrap(),
                "{name}"
            );
            if actual != expected {
                let extra: Vec<_> = actual.iter().filter(|f| !expected.contains(f)).collect();
                let missing: Vec<_> = expected.iter().filter(|f| !actual.contains(f)).collect();
                let first = actual.iter().zip(&expected).position(|(a, e)| a != e);
                differences.push(format!(
                    "{name}: {} candidates for {}, first difference at {first:?}\n  \
                     extra {}: {extra:?}\n  missing {}: {missing:?}",
                    actual.len(),
                    expected.len(),
                    extra.len(),
                    missing.len(),
                ));
                continue;
            }

            let result = resolve_contact(&source, start, requested);
            let error = (result.feet - json_vector(&case["resolved"]["feet"])).abs();
            assert!(
                error.max_element() <= tolerance,
                "{name}: error={error}, result={result:?}"
            );
            assert_eq!(
                result.grounded,
                case["resolved"]["grounded"].as_bool().unwrap(),
                "{name}"
            );
        }
        assert!(differences.is_empty(), "{}", differences.join("\n"));
    }

    /// A grounded idle actor beside a curb edge in zone 230 keeps the reference's height.
    #[test]
    fn idle_actor_at_a_curb_edge_holds_the_reference_height() {
        const FILE_ID: u32 = 330;
        const ASSET_SHA256: &str =
            "4d17ce938e53da7a075d985aba5902723527884b6a86fd2046e90ea232e91433";
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let root = root.with_overlays(vec![]);
        let bytes = std::fs::read(root.resolve(FILE_ID).unwrap().path_under(&root)).unwrap();
        let digest: String = Sha256::digest(&bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        if digest != ASSET_SHA256 {
            eprintln!("SKIP curb-edge idle case: installed DAT hash differs ({digest})");
            return;
        }
        bevy::tasks::AsyncComputeTaskPool::get_or_init(bevy::tasks::TaskPool::new);
        let (meshes, instances) = load_mzb_placed(&root, FILE_ID, None).unwrap();
        let geometry = MzbCollisionGeometry::from_block(build_collision_geometry(
            &meshes,
            &instances,
            Some(FILE_ID),
        ));
        // The reference fell idle from a GM placement at 0.7, was pushed off the edge, and
        // then held 1.70000 at (6.39793, -24.39383) for 4.5 s.
        let mut motion = super::super::reference_motion::ReferenceMotion::default();
        let mut feet = Vec3::new(6.3, -0.7, 24.6);
        for _ in 0..60 {
            feet = motion.advance(&geometry, feet, Vec3::ZERO, 1.0 / 30.0).0;
        }
        assert!(
            feet.distance(Vec3::new(6.39793, -1.7, 24.39383)) < 0.002,
            "{feet:?}"
        );
        // A walk that stops on the edge, where repeated idle queries alternate heights.
        let mut motion = super::super::reference_motion::ReferenceMotion::default();
        let mut feet = Vec3::new(6.2666698, -1.7, 24.6);
        let mut heights = vec![];
        for _ in 0..30 {
            feet = motion.advance(&geometry, feet, Vec3::ZERO, 1.0 / 30.0).0;
            heights.push(feet.y);
        }
        assert!(
            heights[2..].iter().all(|&y| (y - heights[29]).abs() < 1e-6),
            "{heights:?}"
        );
    }
}

/// Zone 47 beside its wall corner, where `!pos` places above the floor.
#[cfg(test)]
mod real_dat_placement_tests {
    use super::{settle_placement, MzbCollisionGeometry};
    use bevy::math::Vec3;
    use kuluu_render::dat_mzb::{build_collision_geometry, load_mzb_placed};

    const ARRIVAL_HEIGHT: f32 = 8.0;
    const FLOOR: f32 = 7.163393;
    const TOLERANCE: f32 = 0.005;

    #[test]
    fn a_placement_beside_a_wall_settles_where_the_reference_does() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let root = root.with_overlays(vec![]);
        let file_id = ffxi_dat::zone_dat::zone_id_to_mzb_file_id(47).unwrap();
        bevy::tasks::AsyncComputeTaskPool::get_or_init(bevy::tasks::TaskPool::new);
        let (meshes, instances) = load_mzb_placed(&root, file_id, None).unwrap();
        let geometry = MzbCollisionGeometry::from_block(build_collision_geometry(
            &meshes,
            &instances,
            Some(file_id),
        ));
        // `!pos x -8.0 -1.3 47` in Bevy coordinates, and the reference's resting point.
        for (x, rest) in [(-1.7, (-1.863, 1.651)), (-1.2, (-0.701, 1.790))] {
            let settled = settle_placement(&geometry, Vec3::new(x, ARRIVAL_HEIGHT, 1.3), FLOOR);
            assert!(
                settled.distance(Vec3::new(rest.0, FLOOR, rest.1)) < TOLERANCE,
                "{x}: {settled}"
            );
        }
    }
}
