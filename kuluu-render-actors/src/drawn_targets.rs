//! Which entities the last drawn frame showed, for Enter and the click on a target.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use kuluu_render_core::components::WorldEntity;
use kuluu_render_core::drawn_view::DrawnView;
use kuluu_render_core::view_camera::OperatorCamera;

use crate::scene::ShadowCaster;

/// The camera and the model boxes of the last drawn frame. Use it before
/// `PostUpdate`, which writes the transforms of the next one.
#[derive(SystemParam)]
pub struct DrawnTargets<'w, 's> {
    camera: Query<'w, 's, (&'static Camera, &'static GlobalTransform), With<OperatorCamera>>,
    bodies: Query<
        'w,
        's,
        (
            &'static WorldEntity,
            &'static ShadowCaster,
            &'static GlobalTransform,
        ),
    >,
}

impl DrawnTargets<'_, '_> {
    /// Whether the reference would have drawn `entity`. An entity counts as
    /// drawn while there is no camera, or no model box to test.
    pub fn draws(&self, entity: &kuluu_snapshot::Entity) -> bool {
        let Some(view) = self
            .camera
            .single()
            .ok()
            .and_then(|(camera, eye)| DrawnView::of_camera(camera, eye))
        else {
            return true;
        };
        if entity.is_door() {
            return view.draws_door(entity.pos);
        }
        self.bodies
            .iter()
            .find(|(body, _, _)| body.id == entity.id)
            .and_then(|(_, boxes, at)| {
                let corners = boxes.corners(entity.animation)?;
                Some(corners.map(|corner| at.transform_point(corner)))
            })
            .is_none_or(|corners| view.draws_body(corners))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::camera::CameraProjection;
    use bevy::ecs::system::RunSystemOnce;
    use ffxi_dat::skel::{BoundingBox, Skeleton};
    use kuluu_snapshot::EntityKind;

    fn drawn(world: &mut World, entity: kuluu_snapshot::Entity) -> bool {
        world
            .run_system_once(move |targets: DrawnTargets| targets.draws(&entity))
            .unwrap()
    }

    #[test]
    fn an_npc_is_tested_by_its_model_box_and_counts_as_drawn_without_one() {
        let mut world = World::new();
        let npc = |id| kuluu_snapshot::Entity {
            kind: EntityKind::Npc,
            ..crate::scene::tests::pc_entity(id, false)
        };
        assert!(drawn(&mut world, npc(7)), "no camera");

        let mut camera = Camera::default();
        camera.computed.clip_from_view = PerspectiveProjection::default().get_clip_from_view();
        let looking = |to: Vec3| GlobalTransform::from(Transform::IDENTITY.looking_to(to, Vec3::Y));
        let eye = world
            .spawn((OperatorCamera, camera, looking(Vec3::NEG_Z)))
            .id();
        let boxes = ShadowCaster::from_skeleton(
            &Skeleton {
                id: ffxi_dat::datid::DatId::from_str("test"),
                joints: Vec::new(),
                references: Vec::new(),
                bounding_boxes: vec![BoundingBox {
                    y_max: -2.0,
                    y_min: 0.0,
                    x_max: 0.8,
                    x_min: -0.8,
                    z_max: 0.8,
                    z_min: -0.8,
                }],
                look_at_limits: Vec::new(),
            },
            1.0,
        );
        world.spawn((
            WorldEntity {
                id: 7,
                act_index: 7,
                kind: EntityKind::Npc,
            },
            boxes,
            GlobalTransform::from_xyz(0.0, 0.0, -5.0),
        ));
        assert!(drawn(&mut world, npc(7)));
        *world.get_mut::<GlobalTransform>(eye).unwrap() = looking(Vec3::Z);
        assert!(!drawn(&mut world, npc(7)));
        assert!(drawn(&mut world, npc(8)), "no model box");
    }
}
