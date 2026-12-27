//! The footprint of a zone-projected element (`ParticleGeneratorDef::zone_projected`).
//!
//! The reference draws the element from 2 yalms above, at a quarter of its size, into a square
//! target with the scene camera's projection. It then lays that target over 10 by 10 yalms of
//! ground. The footprint therefore stretches with the scene camera's zoom and aspect: along world
//! x by the projection's x scale, and along world z by its y scale. The light lands on the floor,
//! not at the element's height: the Raise disc element floats at the target's waist.
//! docs/zone-projected-footprint-observations-20261222.json
//! The reference draws the zone collision triangles themselves with that target, so the light
//! follows slopes, steps and edges.
//! docs/zone-projected-drape-static-implement-d433-w162-20261226.json
//! Nothing outside the 10 by 10 yalm square around the element takes light
//! (docs/zone-projected-footprint-observations-20261222.json, `zone_pass`).
//! The ground takes the blend of `ParticleGeneratorDef::ground_blend`, additive or not.
//! docs/zone-projected-ground-blend-observations-implement-084c-w577-20261225.json

use super::*;
use kuluu_render_gfx::dat_mzb::MzbCollisionGeometry;

const PROJECTION_EYE_HEIGHT: f32 = 2.0;
const PROJECTION_ELEMENT_SCALE: f32 = 0.25;
const PROJECTION_GROUND_SPAN: f32 = 10.0;
/// Keeps a vertex at or above the eye finite.
const PROJECTION_NEAR: f32 = 0.1;

/// The footprint size over the element's own size along world x and z.
pub(super) fn footprint_spread(
    camera: Option<&Projection>,
    background: kuluu_render_core::view_camera::BackgroundAspectRatio,
) -> Vec2 {
    let Some(Projection::Perspective(p)) = camera else {
        return Vec2::ONE;
    };
    let y_scale = 1.0 / (p.fov * 0.5).tan();
    let x_scale = y_scale
        / kuluu_render_core::view_camera::reference_projection_aspect(
            background.scene_aspect(p.aspect_ratio),
        );
    Vec2::new(x_scale, y_scale) * PROJECTION_ELEMENT_SCALE / PROJECTION_EYE_HEIGHT
        * (PROJECTION_GROUND_SPAN * 0.5)
}

/// Clears the zone surface that the light lies on.
const GROUND_CLEARANCE: f32 = 0.02;
/// Triangles thinner than this over the ground plane, in square yalms, draw nothing.
const MIN_AREA: f32 = 1e-6;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Footprint {
    spread: Vec2,
    /// The zone triangles the light can reach, in world space. `None` while no zone collision is
    /// loaded; the footprint then stays flat at the element's height.
    ground: Option<Vec<[Vec3; 3]>>,
}

/// The collision triangles that take light from elements centred in `min..max` on world x and z:
/// those that face up and whose mesh flags word is 0. The reference sets no height limit
/// (docs/zone-projected-drape-static-implement-d433-w162-20261226.json).
fn ground_under(geometry: &MzbCollisionGeometry, min: Vec2, max: Vec2) -> Vec<[Vec3; 3]> {
    let half = Vec2::splat(PROJECTION_GROUND_SPAN * 0.5);
    let (min, max) = (min - half, max + half);
    let mut ground = Vec::new();
    geometry.for_each_triangle_near(min, max, |v, normal, flags| {
        let lo = v[0].min(v[1]).min(v[2]).xz();
        let hi = v[0].max(v[1]).max(v[2]).xz();
        if flags == 0 && normal.y > 0.0 && lo.cmple(max).all() && hi.cmpge(min).all() {
            ground.push(v);
        }
    });
    ground
}

/// A point of a clipped element triangle: its place on world x and z, and its barycentric weights
/// in the element triangle.
type Clipped = (Vec2, Vec3);

/// Keeps the part of `polygon` where `inside` is not negative.
fn clip(polygon: &[Clipped], inside: impl Fn(Vec2) -> f32, out: &mut Vec<Clipped>) {
    out.clear();
    for (i, &a) in polygon.iter().enumerate() {
        let b = polygon[(i + 1) % polygon.len()];
        let (da, db) = (inside(a.0), inside(b.0));
        if da >= 0.0 {
            out.push(a);
        }
        if (da < 0.0) != (db < 0.0) {
            let t = da / (da - db);
            out.push((a.0.lerp(b.0, t), a.1.lerp(b.1, t)));
        }
    }
}

/// The part of the element triangle `element` that lands on the ground triangle `tri`, inside
/// the ground square about `centre`.
fn land(element: [Vec2; 3], centre: Vec2, tri: &[Vec3; 3]) -> Vec<Clipped> {
    let half = PROJECTION_GROUND_SPAN * 0.5;
    let flat = tri.map(Vec3::xz);
    let turn = (flat[1] - flat[0]).perp_dot(flat[2] - flat[0]);
    let lo = element[0].min(element[1]).min(element[2]);
    let hi = element[0].max(element[1]).max(element[2]);
    if turn.abs() < MIN_AREA
        || lo.cmpgt(flat[0].max(flat[1]).max(flat[2])).any()
        || hi.cmplt(flat[0].min(flat[1]).min(flat[2])).any()
    {
        return Vec::new();
    }
    let mut polygon = vec![
        (element[0], Vec3::X),
        (element[1], Vec3::Y),
        (element[2], Vec3::Z),
    ];
    let mut next = Vec::new();
    let mut cut = |inside: &dyn Fn(Vec2) -> f32| {
        clip(&polygon, inside, &mut next);
        std::mem::swap(&mut polygon, &mut next);
    };
    cut(&|p| p.x - (centre.x - half));
    cut(&|p| centre.x + half - p.x);
    cut(&|p| p.y - (centre.y - half));
    cut(&|p| centre.y + half - p.y);
    for i in 0..3 {
        let (a, b) = (flat[i], flat[(i + 1) % 3]);
        cut(&|p| (b - a).perp_dot(p - a) * turn.signum());
    }
    polygon
}

/// Twice the area that `polygon` covers on the ground plane.
fn twice_area(polygon: &[Clipped]) -> f32 {
    polygon
        .iter()
        .zip(polygon.iter().cycle().skip(1))
        .map(|(a, b)| a.0.perp_dot(b.0))
        .sum::<f32>()
        .abs()
}

/// The height of the plane of `tri` at `at`. `tri` must have area on world x and z.
fn height(tri: &[Vec3; 3], at: Vec2) -> f32 {
    let normal = (tri[1] - tri[0]).cross(tri[2] - tri[0]);
    let off = at - tri[0].xz();
    tri[0].y - (normal.x * off.x + normal.z * off.y) / normal.y
}

/// One vertex of a draped mesh, as weights on three vertices of the flat mesh.
pub(super) struct Draped {
    pub(super) from: [u32; 3],
    pub(super) weights: Vec3,
    pub(super) point: Vec3,
}

impl Footprint {
    /// How far the footprint grows a vertex's distance from its element.
    pub(super) fn reach(&self) -> f32 {
        self.spread.max_element().max(1.0)
    }

    /// The mesh-frame moves from an element centre to the lowest and highest ground under it.
    pub(super) fn drops(&self, mesh: &GlobalTransform, centre: Vec3) -> [Vec3; 2] {
        let origin = mesh.transform_point(centre);
        let heights = self.ground.iter().flatten().flatten().map(|v| v.y);
        let (lo, hi) = heights.fold((origin.y, origin.y), |(lo, hi), y| (lo.min(y), hi.max(y)));
        [lo, hi].map(|y| mesh.rotation().inverse() * Vec3::Y * (y - origin.y))
    }

    /// Lays a vertex offset from its element centre flat and stretches it on the world's ground
    /// axes. Seen from above, an upright sheet keeps no width. `offset` is in the mesh frame.
    pub(super) fn offset(&self, mesh: &GlobalTransform, offset: Vec3) -> Vec3 {
        let turn = mesh.rotation();
        let flat = self.flat(turn, offset);
        turn.inverse() * Vec3::new(flat.x, 0.0, flat.y)
    }

    /// Lays the flat element triangles `indices` over the ground: each is cut to the ground
    /// square about the element `centre` and to every ground triangle it crosses, so it follows
    /// slopes, steps and edges. `positions` and `centre` are in the mesh frame. `None` without
    /// zone collision.
    pub(super) fn drape(
        &self,
        mesh: &GlobalTransform,
        centre: Vec3,
        positions: &[[f32; 3]],
        indices: &[u32],
    ) -> Option<(Vec<Draped>, Vec<u32>)> {
        let ground = self.ground.as_ref()?;
        let centre = mesh.transform_point(centre).xz();
        let back = mesh.affine().inverse();
        let (mut vertices, mut out) = (Vec::new(), Vec::new());
        for &from in indices.as_chunks::<3>().0 {
            let element = from.map(|i| {
                mesh.transform_point(Vec3::from_array(positions[i as usize]))
                    .xz()
            });
            if (element[1] - element[0])
                .perp_dot(element[2] - element[0])
                .abs()
                < MIN_AREA
            {
                continue;
            }
            for tri in ground {
                let polygon = land(element, centre, tri);
                if twice_area(&polygon) < MIN_AREA {
                    continue;
                }
                let base = vertices.len() as u32;
                vertices.extend(polygon.iter().map(|&(at, weights)| {
                    let y = height(tri, at) + GROUND_CLEARANCE;
                    Draped {
                        from,
                        weights,
                        point: back.transform_point3(Vec3::new(at.x, y, at.y)),
                    }
                }));
                for k in 1..polygon.len() - 1 {
                    if twice_area(&[polygon[0], polygon[k], polygon[k + 1]]) >= MIN_AREA {
                        out.extend([base, base + k as u32, base + k as u32 + 1]);
                    }
                }
            }
        }
        Some((vertices, out))
    }

    /// Where [`Self::offset`] puts a vertex in the element's ground square: -1 to 1 on world x
    /// and z inside it. The shader discards beyond that.
    pub(super) fn square(&self, mesh: &GlobalTransform, offset: Vec3) -> Vec2 {
        self.flat(mesh.rotation(), offset) / (PROJECTION_GROUND_SPAN * 0.5)
    }

    fn flat(&self, turn: Quat, offset: Vec3) -> Vec2 {
        let world = turn * offset;
        let depth = PROJECTION_EYE_HEIGHT - PROJECTION_ELEMENT_SCALE * world.y;
        let near = PROJECTION_EYE_HEIGHT / depth.max(PROJECTION_NEAR);
        Vec2::new(world.x, world.z) * self.spread * near
    }
}

/// The alpha of an element's colour. Its blend word can fix it, which replaces the keyframe,
/// weather and distance factors. The ground pass of a projected element draws with the same value.
pub(super) fn element_alpha(def: &ParticleGeneratorDef, drawn: f32) -> f32 {
    def.fixed_blend_alpha
        .map_or(drawn, |alpha| f32::from(alpha) / f32::from(u8::MAX))
}

/// Draws `g`'s footprint for the current scene projection and the ground under its elements.
/// A changed footprint rebuilds the mesh.
pub(super) fn set_footprint(
    g: &mut LiveGenerator,
    spread: Vec2,
    geometry: Option<&MzbCollisionGeometry>,
    clock: &CelestialClock,
) {
    if !g.def.zone_projected {
        return;
    }
    let centres = g.particles.iter().map(|p| {
        let world = particle_draw(g, p, clock).world;
        g.entity_world.transform_point(world).xz()
    });
    let span = centres.fold(None, |span: Option<(Vec2, Vec2)>, at| {
        let (min, max) = span.unwrap_or((at, at));
        Some((min.min(at), max.max(at)))
    });
    let ground = geometry
        .zip(span)
        .map(|(geometry, (min, max))| ground_under(geometry, min, max));
    let footprint = Some(Footprint { spread, ground });
    if g.footprint != footprint {
        g.footprint = footprint;
        g.built_key = MeshKey::Empty;
    }
}

/// Appends each draped vertex as a blend of the flat vertices in `source`, which holds one
/// attribute of the flat mesh.
pub(super) fn blend<const N: usize>(
    vertices: &[Draped],
    source: &[[f32; N]],
    out: &mut Vec<[f32; N]>,
) {
    out.extend(vertices.iter().map(|v| {
        std::array::from_fn(|i| {
            let at = |k: usize| source[v.from[k] as usize][i] * v.weights[k];
            at(0) + at(1) + at(2)
        })
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat(spread: Vec2) -> Footprint {
        Footprint {
            spread,
            ground: None,
        }
    }

    /// The reference matrix at 1280x720 reads x 1.0814, y 1.8229 at focal 350 and x 1.5264,
    /// y 2.5729 at focal 494. The 1.44 yalm half size of the Stone puff then lands at 1.37 by 2.32.
    #[test]
    fn the_footprint_follows_the_scene_projection() {
        let spread = |focal: f32| {
            footprint_spread(
                Some(&Projection::Perspective(PerspectiveProjection {
                    fov: 2.0 * (192.0 / focal).atan(),
                    aspect_ratio: 1280.0 / 720.0,
                    ..default()
                })),
                Default::default(),
            )
        };
        assert!(spread(350.0).abs_diff_eq(Vec2::new(0.6759, 1.1393), 1e-3));
        assert!(spread(494.0).abs_diff_eq(Vec2::new(0.9540, 1.6081), 1e-3));
        assert_eq!(footprint_spread(None, Default::default()), Vec2::ONE);
    }

    #[test]
    fn an_actor_frame_stretches_on_world_axes() {
        let quarter = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
        let mesh = GlobalTransform::from(Transform::from_rotation(quarter));
        let stretched = flat(Vec2::new(0.5, 2.0)).offset(&mesh, Vec3::X);
        assert!(stretched.abs_diff_eq(Vec3::X * 2.0, 1e-6), "{stretched}");
    }

    #[test]
    fn a_vertex_past_the_ground_square_reads_outside_it() {
        let footprint = flat(Vec2::new(0.5, 2.0));
        let at = |offset| footprint.square(&GlobalTransform::IDENTITY, offset);
        assert_eq!(at(Vec3::new(5.0, 0.0, 1.25)), Vec2::new(0.5, 0.5));
        assert_eq!(at(Vec3::new(0.0, 0.0, -3.0)), Vec2::new(0.0, -1.2));
    }

    /// A vertex 4 yalms up sits 1 yalm from the eye that is 2 above the centre.
    #[test]
    fn an_upright_sheet_lies_flat() {
        let foot = flat(Vec2::ONE).offset(&GlobalTransform::IDENTITY, Vec3::new(1.0, 4.0, 0.0));
        assert!(foot.abs_diff_eq(Vec3::X * 2.0, 1e-6), "{foot}");
    }

    /// Leviathan's `nam3` (ROM/118/61.DAT) has the mesh blend word 0x5068.
    #[test]
    fn a_fixed_alpha_word_replaces_the_element_alpha() {
        let def = |zone_projected| ParticleGeneratorDef {
            zone_projected,
            fixed_blend_alpha: Some(0xA0),
            ..default()
        };
        assert_eq!(element_alpha(&def(true), 0.1), 160.0 / 255.0);
        assert_eq!(element_alpha(&def(false), 0.1), 160.0 / 255.0);
        assert_eq!(element_alpha(&ParticleGeneratorDef::default(), 0.1), 0.1);
    }

    /// A level or sloped floor quad from `x0` to `x1`, z -20 to 20, rising from `y0` to `y1`.
    fn floor(x0: f32, x1: f32, y0: f32, y1: f32) -> [[Vec3; 3]; 2] {
        let a = Vec3::new(x0, y0, -20.0);
        let b = Vec3::new(x1, y1, -20.0);
        let c = Vec3::new(x1, y1, 20.0);
        let d = Vec3::new(x0, y0, 20.0);
        [[a, c, b], [a, d, c]]
    }

    /// Drapes one element triangle of half size `half` centred 1 yalm over the origin.
    fn draped(ground: Vec<[Vec3; 3]>, half: f32) -> Vec<Vec3> {
        let footprint = Footprint {
            spread: Vec2::ONE,
            ground: Some(ground),
        };
        let centre = Vec3::Y;
        let positions = [[-half, 1.0, -half], [half, 1.0, -half], [0.0, 1.0, half]];
        let (vertices, indices) = footprint
            .drape(&GlobalTransform::IDENTITY, centre, &positions, &[0, 1, 2])
            .expect("zone collision is loaded");
        for v in &vertices {
            let from = v.from.map(|i| Vec3::from_array(positions[i as usize]));
            let at = from[0] * v.weights.x + from[1] * v.weights.y + from[2] * v.weights.z;
            assert!(at.xz().abs_diff_eq(v.point.xz(), 1e-4), "{at} {}", v.point);
        }
        indices
            .iter()
            .map(|&i| vertices[i as usize].point)
            .collect()
    }

    fn area(points: &[Vec3]) -> f32 {
        points
            .as_chunks::<3>()
            .0
            .iter()
            .map(|t| 0.5 * (t[1] - t[0]).xz().perp_dot((t[2] - t[0]).xz()).abs())
            .sum()
    }

    #[test]
    fn a_footprint_follows_a_slope() {
        let points = draped(floor(-20.0, 20.0, -5.0, 5.0).to_vec(), 2.0);
        assert!((area(&points) - 8.0).abs() < 1e-3);
        for p in points {
            let on = p.x * 0.25 + GROUND_CLEARANCE;
            assert!((p.y - on).abs() < 1e-4, "{p}");
        }
    }

    /// Each side of a step edge takes its own height, however far below the element it lies.
    #[test]
    fn a_footprint_splits_at_a_step() {
        let mut ground = floor(-20.0, 0.0, 0.0, 0.0).to_vec();
        ground.extend(floor(0.0, 20.0, -30.0, -30.0));
        let points = draped(ground, 2.0);
        assert!((area(&points) - 8.0).abs() < 1e-3);
        for t in points.as_chunks::<3>().0 {
            let low = t.iter().map(|p| p.x).sum::<f32>() > 0.0;
            let on = if low { -30.0 } else { 0.0 } + GROUND_CLEARANCE;
            assert!(t.iter().all(|p| (p.y - on).abs() < 1e-4), "{t:?}");
        }
    }

    #[test]
    fn a_footprint_stops_at_the_ground_square_and_the_floor_edge() {
        let cut = draped(floor(-20.0, 20.0, 0.0, 0.0).to_vec(), 20.0);
        assert!((area(&cut) - 100.0).abs() < 1e-2, "{}", area(&cut));
        assert!(cut.iter().all(|p| p.xz().abs().max_element() <= 5.0 + 1e-4));
        let ledge = draped(floor(-20.0, 0.0, 0.0, 0.0).to_vec(), 2.0);
        assert!((area(&ledge) - 4.0).abs() < 1e-3);
        assert!(draped(Vec::new(), 2.0).is_empty());
    }
}
