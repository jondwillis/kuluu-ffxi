//! Which generators emit for the current camera.
//!
//! The contract is in docs/particle-emission-view-box-static-read-implement-084c-w661-20261226.json.

use bevy::prelude::*;
use ffxi_dat::particle_gen::{EmitViewBox, ParticleGeneratorDef};

use super::{emitter_position, out_of_emit_range, range_exempt, LiveGenerator};

/// The camera as the view-box test sees it.
#[derive(Clone, Copy)]
pub(super) struct EmitView {
    from_world: bevy::math::Affine3A,
    /// The cotangent of half the field of view, across and up.
    cot: Vec2,
    near: f32,
}

impl EmitView {
    /// `None` for a camera with no perspective, which blocks nothing.
    pub(super) fn new(camera: &GlobalTransform, projection: Option<&Projection>) -> Option<Self> {
        let Some(Projection::Perspective(perspective)) = projection else {
            return None;
        };
        let up = 1.0 / (perspective.fov * 0.5).tan();
        Some(Self {
            from_world: camera.affine().inverse(),
            cot: Vec2::new(up / perspective.aspect_ratio, up),
            near: perspective.near,
        })
    }

    /// Whether at least one corner of a box lands on the screen. A corner behind the camera counts
    /// where its mirrored depth would put it, and a box around the camera with every corner off
    /// the screen does not count.
    fn sees_box(&self, center: Vec3, turn: Quat, bounds: &EmitViewBox) -> bool {
        let half = Vec3::from_array(bounds.half_extent);
        let mut on_screen = false;
        for corner in 0..8u8 {
            let side = |axis: u8| if (corner >> axis) & 1 == 0 { -1.0 } else { 1.0 };
            let offset = turn * (half * Vec3::new(side(0), side(1), side(2)));
            let view = self.from_world.transform_point3(center + offset);
            let depth = if view.z == 0.0 { 1.0 } else { view.z.abs() };
            on_screen |= (view.truncate() * self.cot / depth).abs().max_element() < 1.0;
            if bounds.whole_depth && -view.z < self.near {
                return false;
            }
        }
        on_screen
    }
}

/// Whether the DAT gives the generator a camera test that can block its emission.
pub(super) fn has_camera_gate(def: &ParticleGeneratorDef) -> bool {
    (def.emit_cull.is_some() || def.emit_view_box.is_some()) && !range_exempt(def)
}

/// Whether the camera blocks the generator's emission, or `None` for a generator with no camera
/// test. A continuous or life-0 generator is never blocked.
pub(super) fn blocked(
    g: &LiveGenerator,
    eye: Vec3,
    view: Option<&EmitView>,
    zone_draw: f32,
) -> Option<bool> {
    let range = out_of_emit_range(g, eye, zone_draw);
    let bounds = g
        .def
        .emit_view_box
        .filter(|_| !g.camera_relative && !g.camera_space);
    let Some(bounds) = bounds else {
        return range;
    };
    if range_exempt(&g.def) {
        return Some(false);
    }
    let turn = if g.actor_local {
        g.entity_world.rotation()
    } else {
        g.frame_rot
    };
    let unseen = view.is_some_and(|view| !view.sees_box(emitter_position(g), turn, &bounds));
    Some(range == Some(true) || unseen)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Zone 273, d_pi/effe/iccl, in Bevy axes.
    const TPS1: (Vec3, [f32; 3]) = (Vec3::new(254.29, -21.23, -472.47), [1.0, 1.0, 1.0]);
    const TPS0: (Vec3, [f32; 3]) = (Vec3::new(254.29, -20.78, -472.47), [1.0, 1.0, 1.0]);
    const TSB0: (Vec3, [f32; 3]) = (Vec3::new(254.22, -14.83, -472.39), [1.0, 4.0, 1.0]);

    fn view(eye: Vec3, forward: Vec3) -> EmitView {
        const DEFAULT_FOCAL: f32 = 350.0;
        const HALF_SCREEN: f32 = 192.0;
        let camera =
            GlobalTransform::from(Transform::from_translation(eye).looking_to(forward, Vec3::Y));
        let projection = Projection::Perspective(PerspectiveProjection {
            fov: 2.0 * (HALF_SCREEN / DEFAULT_FOCAL).atan(),
            aspect_ratio: 16.0 / 9.0,
            ..default()
        });
        EmitView::new(&camera, Some(&projection)).unwrap()
    }

    fn sees(view: &EmitView, (center, half_extent): (Vec3, [f32; 3]), whole_depth: bool) -> bool {
        let bounds = EmitViewBox {
            half_extent,
            whole_depth,
        };
        view.sees_box(center, Quat::IDENTITY, &bounds)
    }

    #[test]
    fn the_view_box_gives_the_reference_emission_at_the_iccl_poses() {
        let base = Vec3::new(254.33, -19.56, -472.49);
        for (eye, forward, want) in [
            (
                base,
                Vec3::new(-0.987, -0.001, -0.163),
                [false, true, false],
            ),
            (
                Vec3::new(254.35, -19.56, -472.63),
                Vec3::new(-0.584, 0.0, -0.812),
                [true, true, true],
            ),
            (
                Vec3::new(254.3, -18.06, -468.5),
                Vec3::new(-0.039, 0.353, 0.935),
                [true, true, true],
            ),
        ] {
            let view = view(eye, forward);
            let got = [TPS1, TPS0, TSB0].map(|emitter| sees(&view, emitter, false));
            assert_eq!(got, want, "tps1, tps0, tsb0 from {eye} toward {forward}");
        }
    }

    #[test]
    fn a_box_behind_the_camera_counts_unless_its_whole_depth_must_show() {
        let view = view(Vec3::ZERO, Vec3::NEG_Z);
        let behind = (Vec3::new(0.0, 0.0, 10.0), [1.0; 3]);
        let ahead = (Vec3::new(0.0, 0.0, -10.0), [1.0; 3]);
        let aside = (Vec3::new(100.0, 0.0, -10.0), [1.0; 3]);
        assert!(sees(&view, behind, false));
        assert!(!sees(&view, behind, true));
        assert!(sees(&view, ahead, true));
        assert!(!sees(&view, aside, false));
    }
}
