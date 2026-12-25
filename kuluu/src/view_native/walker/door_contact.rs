//! Closed door and gate faces as terrain contact faces (kuluu-next-0cy.28).
//!
//! The reference tests a closed door or gate box through the same contact pass as the zone
//! collision mesh. Its rest distance and per-frame cycle from the face are then those of any wall.
//! It links each box into the zone's contact cells as a section of its own, after the cell's
//! mesh faces (docs/mzb-linked-section-contact-reference-implement-084c-w509-20261225.json).
//! This source gives the closed doors to the one contact owner, with no door-specific rule.
use super::obstacles::DoorObstacle;
use super::reference_contact::{ContactFace, ContactSource};
use bevy::math::{Vec2, Vec3};
use ffxi_dat::zone_interaction::ZoneInteraction;
use kuluu_render::dat_mzb::{MzbCollisionGeometry, TerrainContactGrid};

/// Horizontal reach added to a box before a query culls it: the contact radius plus a margin.
const REACH: f32 = 1.0;
/// A door wider or deeper than this takes a section in each cell that it covers.
const SINGLE_CELL_SIZE: f32 = 7.0;
/// Sample spacing over a large door's bounds: one contact cell.
const SAMPLE_STEP: f32 = 4.0;
const MAX_DOOR_SECTIONS: usize = 96;

/// Box corners as fractions of the RID size, in game axes (y down).
const CORNERS: [[f32; 3]; 8] = [
    [-0.5, -0.5, 0.5],
    [0.5, -0.5, 0.5],
    [-0.5, -0.5, -0.5],
    [0.5, -0.5, -0.5],
    [-0.5, 0.5, 0.5],
    [0.5, 0.5, 0.5],
    [-0.5, 0.5, -0.5],
    [0.5, 0.5, -0.5],
];
/// Corner triples in the reference's candidate order and vertex order, two for each side.
const TRIANGLES: [[usize; 3]; 12] = [
    [2, 3, 6],
    [3, 7, 6],
    [0, 2, 4],
    [2, 6, 4],
    [1, 0, 5],
    [0, 4, 5],
    [3, 1, 7],
    [1, 5, 7],
    [6, 7, 4],
    [7, 5, 4],
    [0, 1, 2],
    [1, 3, 2],
];
/// Outward normal of each successive triangle pair, in the same axes.
const SIDE_NORMALS: [[f32; 3]; 6] = [
    [0.0, 0.0, -1.0],
    [-1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0],
    [1.0, 0.0, 0.0],
    [0.0, 1.0, 0.0],
    [0.0, -1.0, 0.0],
];

/// A RID door's section in the reference's contact cells.
#[derive(Clone)]
pub struct DoorSection {
    /// Faces in contact order and contact winding.
    pub faces: Vec<ContactFace>,
    /// Lowest and highest Bevy y.
    vertical_bounds: [f32; 2],
    /// Bevy (x, z) points whose cells hold the section, in the reference's sample order.
    samples: Vec<Vec2>,
}

impl DoorSection {
    /// `None` for a negative RID size: the reference mirrors that box, which Kuluu does not yet do.
    pub(crate) fn from_rid(rect: &ZoneInteraction) -> Option<Self> {
        let [size_x, size_y, size_z] = rect.size;
        if size_x < 0.0 || size_y < 0.0 || size_z < 0.0 {
            return None;
        }
        let [px, py, pz] = rect.position;
        let (sin, cos) = rect.orientation[1].sin_cos();
        let turn = |x: f32, z: f32| Vec2::new(x * cos + z * sin, -x * sin + z * cos);
        let corners = CORNERS.map(|[x, y, z]| {
            let plan = turn(x * size_x, z * size_z);
            Vec3::new(plan.x + px, -(y * size_y + py), -(plan.y + pz))
        });
        let faces = TRIANGLES
            .iter()
            .enumerate()
            .map(|(index, triangle)| {
                let [x, y, z] = SIDE_NORMALS[index / 2];
                let plan = turn(x, z);
                ContactFace {
                    vertices: triangle.map(|corner| corners[corner]),
                    normal: Vec3::new(plan.x, -y, -plan.y),
                }
            })
            .collect();
        let samples = if size_x <= SINGLE_CELL_SIZE && size_z <= SINGLE_CELL_SIZE {
            vec![Vec2::new(px, -pz)]
        } else {
            let one = turn(-0.5 * size_x, -0.5 * size_z) + Vec2::new(px, pz);
            let other = turn(0.5 * size_x, 0.5 * size_z) + Vec2::new(px, pz);
            let (low, high) = (one.min(other), one.max(other));
            let end = high + Vec2::splat(SAMPLE_STEP - 1e-5);
            let mut samples = Vec::new();
            let mut z = low.y;
            while z < end.y {
                let mut x = low.x;
                while x < end.x {
                    samples.push(Vec2::new(x.min(high.x), -z.min(high.y)));
                    x += SAMPLE_STEP;
                }
                z += SAMPLE_STEP;
            }
            samples
        };
        Some(Self {
            faces,
            vertical_bounds: [-(py + size_y * 0.5), -(py - size_y * 0.5)],
            samples,
        })
    }

    /// Whether the box's height range meets the motion segment widened by the contact radius.
    pub(super) fn touches(&self, start: Vec3, end: Vec3) -> bool {
        self.vertical_bounds[0] <= start.y.max(end.y) + 0.5
            && self.vertical_bounds[1] >= start.y.min(end.y) - 0.5
    }

    /// Whether `cell` of `grid` is among the first distinct cells under the samples.
    pub(super) fn covers(&self, grid: TerrainContactGrid, cell: (u16, u16)) -> bool {
        let cell = (i32::from(cell.0), i32::from(cell.1));
        let mut seen = Vec::new();
        for sample in &self.samples {
            let under = grid.cell_of(sample.x, sample.y);
            if under == cell {
                return true;
            }
            if !seen.contains(&under) {
                seen.push(under);
                if seen.len() == MAX_DOOR_SECTIONS {
                    break;
                }
            }
        }
        false
    }
}

/// Zone geometry plus the faces of the doors that are closed this tick.
pub struct GeometryWithDoors<'a, S: ContactSource = MzbCollisionGeometry> {
    pub geom: &'a S,
    pub doors: &'a [DoorObstacle],
}

pub(super) fn near(door: &DoorObstacle, start: Vec3, end: Vec3) -> bool {
    let low = start.min(end) - Vec3::splat(REACH);
    let high = start.max(end) + Vec3::splat(REACH);
    door.min.cmple(high).all() && door.max.cmpge(low).all()
}

impl<S: ContactSource> ContactSource for GeometryWithDoors<'_, S> {
    fn ground_below(&self, feet: Vec3, ceiling: f32) -> Option<f32> {
        self.geom.ground_below(feet, ceiling)
    }

    fn ground_gate(&self, feet: Vec3) -> bool {
        self.geom.ground_gate(feet)
    }

    fn candidates(&self, start: Vec3, end: Vec3) -> Option<Vec<ContactFace>> {
        let mut faces = self.geom.candidates_with_doors(start, end, self.doors)?;
        faces.extend(
            self.doors
                .iter()
                .filter(|door| door.section.is_none() && near(door, start, end))
                .flat_map(|door| door.tris.iter())
                .map(|&(vertices, normal)| ContactFace {
                    // These boxes wind counter-clockwise about their normal; the contact
                    // pass takes the opposite winding, as the zone faces' swap does.
                    vertices: [vertices[0], vertices[2], vertices[1]],
                    normal,
                }),
        );
        Some(faces)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view_native::walker::obstacles::{furniture_obstacle, rid_obstacle};
    use crate::view_native::walker::reference_motion::{ReferenceMotion, FRAME_SECONDS};
    use bevy::math::Quat;
    use bevy::transform::components::Transform;
    use ffxi_dat::datid::DatId;
    use kuluu_render::mog_house::FurnitureCollisionBox;

    struct Floor;
    impl ContactSource for Floor {
        fn candidates(&self, _: Vec3, _: Vec3) -> Option<Vec<ContactFace>> {
            Some(vec![ContactFace {
                vertices: [
                    Vec3::new(-40.0, 0.0, -40.0),
                    Vec3::new(40.0, 0.0, -40.0),
                    Vec3::new(0.0, 0.0, 40.0),
                ],
                normal: Vec3::Y,
            }])
        }
    }

    fn rid(size: [f32; 3]) -> ZoneInteraction {
        ZoneInteraction {
            position: [0.345, -1.565, -0.5],
            rect_class: 0,
            orientation: [0.0, 0.0, 0.0],
            size,
            source_id: DatId::from_str("_1b0"),
            dest_id: None,
            param: 0,
            terrain_flags: 0,
            map_id: 0,
            elevator_bottom_y: 0.0,
            elevator_top_y: 0.0,
        }
    }

    /// Zone 47 door _1b0: centre (0.345, -0.5), 2.804 by 0.175 in plan, 3.13 tall.
    fn door() -> DoorObstacle {
        rid_obstacle(&rid([2.804, 3.13, 0.175]))
    }

    /// Distances from the south face (Bevy z 0.5875) of each frame while the player holds into it.
    fn rest_distances(start_z: f32, face: f32, toward: f32) -> Vec<f32> {
        let doors = [door()];
        let source = GeometryWithDoors {
            geom: &Floor,
            doors: &doors,
        };
        let mut motion = ReferenceMotion::default();
        let mut feet = Vec3::new(0.345, 0.0, start_z);
        let step = Vec3::new(0.0, 0.0, toward * 5.0 / 30.0 * 1.0);
        let mut out = Vec::new();
        for _ in 0..40 {
            feet = motion.advance(&source, feet, step, FRAME_SECONDS as f32).0;
            out.push((feet.z - face).abs());
        }
        out
    }

    #[test]
    fn a_closed_door_face_is_a_wall_for_the_reference_contact() {
        let doors = [door()];
        assert!(!doors[0].tris.is_empty());
        let distances = rest_distances(1.9, 0.5875, -1.0);
        let tail = &distances[distances.len() - 6..];
        assert!(
            tail.iter().all(|d| (0.45..=0.75).contains(d)),
            "rest {tail:?}"
        );
        assert!(
            tail.windows(2).any(|w| (w[0] - w[1]).abs() > 0.05),
            "no cycle {tail:?}"
        );
    }

    #[test]
    fn the_north_face_holds_the_player_out_too() {
        let distances = rest_distances(-0.8, 0.4125, 1.0);
        let tail = &distances[distances.len() - 6..];
        assert!(tail.iter().all(|d| (0.45..=0.75).contains(d)), "{tail:?}");
    }

    /// The Simple Bed of the Mog House movement trial: its side face at x -3.6.
    /// The reference stopped at x -3.05.
    #[test]
    fn a_furniture_box_stops_the_player_short_of_its_face() {
        let bed = [furniture_obstacle(
            &Transform::from_xyz(-4.8, 0.0, 1.8)
                .with_rotation(Quat::from_rotation_x(std::f32::consts::PI)),
            &FurnitureCollisionBox {
                min: Vec3::new(-1.2, -1.0, -1.8),
                max: Vec3::new(1.2, 0.35, 1.8),
            },
        )];
        let source = GeometryWithDoors {
            geom: &Floor,
            doors: &bed,
        };
        let mut motion = ReferenceMotion::default();
        let mut feet = Vec3::new(-1.9, 0.0, 1.8);
        let step = Vec3::new(-5.0 / 30.0, 0.0, 0.0);
        let mut rests = Vec::new();
        for _ in 0..40 {
            feet = motion.advance(&source, feet, step, FRAME_SECONDS as f32).0;
            rests.push(feet.x);
        }
        let tail = &rests[rests.len() - 6..];
        assert!(
            tail.iter().all(|x| (-3.15..=-2.85).contains(x)),
            "rest {tail:?}"
        );
    }

    #[test]
    fn a_rid_door_gives_the_recorded_triangles_in_order() {
        let section = door().section.unwrap();
        assert_eq!(section.faces.len(), 12);
        // The first pair is the side at game -z (Bevy z 0.5875), the last is the game +y side.
        for face in &section.faces[..2] {
            assert_eq!(face.normal, Vec3::new(0.0, 0.0, 1.0));
            assert!(face.vertices.iter().all(|v| (v.z - 0.5875).abs() < 1e-5));
        }
        for face in &section.faces[10..] {
            assert!(face.normal.y > 0.99, "{:?}", face.normal);
            assert!(face.vertices.iter().all(|v| (v.y - 3.13).abs() < 1e-5));
        }
        // Recorded corners 2, 3 and 6 of the box.
        let expected = [
            Vec3::new(-1.057, 3.13, 0.5875),
            Vec3::new(1.747, 3.13, 0.5875),
            Vec3::new(-1.057, 0.0, 0.5875),
        ];
        for (vertex, expected) in section.faces[0].vertices.iter().zip(expected) {
            assert!(vertex.distance(expected) < 1e-4, "{vertex}");
        }
    }

    #[test]
    fn a_small_door_takes_the_centre_cell_and_a_large_one_each_covered_cell() {
        let grid = TerrainContactGrid {
            width: 32,
            depth: 32,
            extended: false,
        };
        let small = door().section.unwrap();
        assert!(small.covers(grid, (16, 15)));
        assert!(!small.covers(grid, (15, 15)));
        let mut rect = rid([2.0, 3.0, 0.5]);
        rect.size = [9.0, 3.0, 0.5];
        let large = DoorSection::from_rid(&rect).unwrap();
        for column in 14..=17 {
            assert!(large.covers(grid, (column, 15)), "{column}");
        }
        assert!(!large.covers(grid, (18, 15)));
    }

    #[test]
    fn a_negative_size_door_keeps_its_box_faces() {
        let door = rid_obstacle(&rid([-2.8, 3.13, 0.175]));
        assert!(door.section.is_none());
        assert_eq!(door.tris.len(), 12);
    }

    #[test]
    fn a_far_door_adds_no_faces() {
        let doors = [door()];
        let source = GeometryWithDoors {
            geom: &Floor,
            doors: &doors,
        };
        let faces = source
            .candidates(Vec3::new(30.0, 0.5, 30.0), Vec3::new(30.0, 0.5, 29.0))
            .unwrap();
        assert_eq!(faces.len(), 1);
    }
}
