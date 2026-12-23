//! Closed door and gate faces as terrain contact faces (kuluu-next-0cy.28).
//!
//! The reference tests a closed door or gate box through the same contact pass as the zone
//! collision mesh. Its rest distance and per-frame cycle from the face are then those of any wall.
//! This source adds the closed boxes' faces to the zone faces so the one contact owner resolves
//! both, with no door-specific rule.
use super::obstacles::DoorObstacle;
use super::reference_contact::{ContactFace, ContactSource};
use bevy::math::Vec3;
use kuluu_render::dat_mzb::MzbCollisionGeometry;

/// Horizontal reach added to a box before a query culls it: the contact radius plus a margin.
const REACH: f32 = 1.0;

/// Zone geometry plus the faces of the doors that are closed this tick.
pub struct GeometryWithDoors<'a, S: ContactSource = MzbCollisionGeometry> {
    pub geom: &'a S,
    pub doors: &'a [DoorObstacle],
}

fn near(door: &DoorObstacle, start: Vec3, end: Vec3) -> bool {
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
        let mut faces = self.geom.candidates(start, end)?;
        faces.extend(
            self.doors
                .iter()
                .filter(|door| near(door, start, end))
                .flat_map(|door| door.tris.iter())
                .map(|&(vertices, normal)| ContactFace {
                    // The door boxes wind counter-clockwise about their normal; the contact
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
    use ffxi_dat::{datid::DatId, zone_interaction::ZoneInteraction};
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

    /// Zone 47 door _1b0: centre (0.345, -0.5), 2.804 by 0.175 in plan, 3.13 tall.
    fn door() -> DoorObstacle {
        rid_obstacle(&ZoneInteraction {
            position: [0.345, -1.565, -0.5],
            rect_class: 0,
            orientation: [0.0, 0.0, 0.0],
            size: [2.804, 3.13, 0.175],
            source_id: DatId::from_str("_1b0"),
            dest_id: None,
            param: 0,
            terrain_flags: 0,
            map_id: 0,
            elevator_bottom_y: 0.0,
            elevator_top_y: 0.0,
        })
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
