use bevy::camera::primitives::Aabb;
use bevy::camera::visibility::ViewVisibility;
use bevy::math::Affine3A;
use bevy::prelude::*;
use kuluu_render::camera::OperatorCamera;
use kuluu_render::dat_mzb::{DrawDistance, MMB_LOAD_DISTANCE_MARGIN};
use kuluu_render::ffxi_actor_render::FfxiActorMeshChild;
use kuluu_render::lens_flare::SunOcclusion;
use kuluu_render::sun_moon::{sun_direction, VanaSky, SKY_RADIUS};
use kuluu_render::weather::ZoneWeather;

use super::collision_bvh::{CollisionBvh, ZoneCollisionBvh};

// The reference flare scales every quad's alpha by the depth-tested fraction of an 80x45
// pixel box centred on the sun, at a 720-pixel-tall viewport. The flare pass applies the
// on-screen share of that box (lens_flare.wesl); this is the unoccluded share of the on-screen
// part, estimated with one tap per box cell. Both use the same box size.
use kuluu_render::lens_flare::{SUN_BOX_HALF_PX, SUN_BOX_REFERENCE_HEIGHT_PX};
const SUN_BOX_COLUMNS: usize = 16;
const SUN_BOX_ROWS: usize = 9;
const SUN_BOX_TAP_COUNT: usize = SUN_BOX_COLUMNS * SUN_BOX_ROWS;
// A distance along the sun ray inside every camera's near and far planes.
const SUN_PROJECTION_DISTANCE: f32 = 10.0;

// One ray per box cell centre, or None for a cell outside the viewport. `ray` maps a viewport
// point to its world-space direction.
fn sun_box_taps(
    sun_px: Vec2,
    viewport: Vec2,
    mut ray: impl FnMut(Vec2) -> Option<Vec3>,
) -> [Option<Vec3>; SUN_BOX_TAP_COUNT] {
    let half = SUN_BOX_HALF_PX * (viewport.y / SUN_BOX_REFERENCE_HEIGHT_PX);
    let cell = half * 2.0 / Vec2::new(SUN_BOX_COLUMNS as f32, SUN_BOX_ROWS as f32);
    std::array::from_fn(|i| {
        let (col, row) = (i % SUN_BOX_COLUMNS, i / SUN_BOX_COLUMNS);
        let px = sun_px - half + cell * Vec2::new(col as f32 + 0.5, row as f32 + 0.5);
        let on_screen = px.cmpge(Vec2::ZERO).all() && px.cmplt(viewport).all();
        on_screen.then(|| ray(px)).flatten()
    })
}

// The widest angle between the sun and any on-screen tap, for the actor corridor prefilter.
fn sun_box_cone(sun_dir: Vec3, taps: &[Option<Vec3>]) -> f32 {
    taps.iter()
        .flatten()
        .map(|dir| dir.angle_between(sun_dir))
        .fold(0.0, f32::max)
}

// The reference's box is depth-tested, so a drawn character in front of the sun dims the flare
// as terrain does. The zone BVH
// holds no actors; their stand-in is the pose-tracked submesh Aabbs update_actor_mesh_aabbs
// already maintains for frustum culling, ray-tested as OBBs in each mesh's local space.
struct ActorOccluder {
    local_from_world: Affine3A,
    min: Vec3,
    max: Vec3,
}

fn actor_sun_occluder(
    world_from_local: &Affine3A,
    aabb: &Aabb,
    origin: Vec3,
    sun_dir: Vec3,
    cone: f32,
    reach: f32,
) -> Option<ActorOccluder> {
    let m = world_from_local.matrix3;
    let max_scale = m
        .x_axis
        .length()
        .max(m.y_axis.length())
        .max(m.z_axis.length());
    let radius = max_scale * Vec3::from(aabb.half_extents).length();
    let to_center = world_from_local.transform_point3(aabb.center.into()) - origin;
    let along = to_center.dot(sun_dir);
    if along + radius <= 0.0 || along - radius >= reach {
        return None;
    }
    let perp = (to_center - sun_dir * along).length();
    let corridor = along.max(0.0) * cone.tan() + radius;
    (perp <= corridor).then(|| ActorOccluder {
        local_from_world: world_from_local.inverse(),
        min: aabb.min().into(),
        max: aabb.max().into(),
    })
}

// Slab test; dir is unit-length in world space and stays unnormalized in local
// space, so t is in world units and comparable to reach.
fn ray_hits_actor(occ: &ActorOccluder, origin: Vec3, dir: Vec3, max_t: f32) -> bool {
    let o = occ.local_from_world.transform_point3(origin);
    let d = occ.local_from_world.transform_vector3(dir);
    let inv_d = d.recip();
    let t1 = (occ.min - o) * inv_d;
    let t2 = (occ.max - o) * inv_d;
    let t_enter = t1.min(t2).max_element().max(0.0);
    let t_exit = t1.max(t2).min_element().min(max_t);
    t_enter <= t_exit
}

fn sun_visibility_target(
    bvh: Option<&CollisionBvh>,
    actors: &[ActorOccluder],
    origin: Vec3,
    taps: &[Option<Vec3>],
    reach: f32,
) -> f32 {
    let unoccluded = taps
        .iter()
        .flatten()
        .filter(|dir| {
            bvh.is_none_or(|bvh| bvh.ray_cast(origin, **dir, reach).is_none())
                && !actors
                    .iter()
                    .any(|a| ray_hits_actor(a, origin, **dir, reach))
        })
        .count();
    match taps.iter().flatten().count() {
        0 => 1.0,
        on_screen => unoccluded as f32 / on_screen as f32,
    }
}

// The reference's box is depth-tested, so only geometry drawn that frame occludes, while our
// collision BVH holds the whole zone block. Three bounds decide what the player can see: zone
// placements are only spawned inside the zone draw distance * MMB_LOAD_DISTANCE_MARGIN
// (dat_mmb.rs process_load_mmb_requests) and culled at the draw distance itself
// (dat_mzb.rs select_zone_mmb_lod), DAT distance fog leaves no contrast past its visibility
// distance while the sky dome is drawn unfogged (weather.rs apply_zone_weather), and the sun
// billboard itself sits at SKY_RADIUS so anything past it is behind the sun.
fn occlusion_reach(draw_distance: f32, fog_visibility: Option<f32>) -> f32 {
    (draw_distance * MMB_LOAD_DISTANCE_MARGIN)
        .min(fog_visibility.unwrap_or(f32::INFINITY))
        .min(SKY_RADIUS)
}

pub fn update_sun_occlusion_system(
    sky: Res<VanaSky>,
    zone_bvh: Res<ZoneCollisionBvh>,
    settings: Res<kuluu_render::graphics_settings::GraphicsSettings>,
    draw: Res<DrawDistance>,
    zone_weather: Res<ZoneWeather>,
    cam_q: Query<(&Camera, &GlobalTransform), With<OperatorCamera>>,
    actor_q: Query<(&GlobalTransform, &Aabb, &ViewVisibility), With<FfxiActorMeshChild>>,
    mut occlusion: ResMut<SunOcclusion>,
) {
    let reach = occlusion_reach(
        draw.world,
        zone_weather.fog_visibility_dist(settings.draw_distance_scale),
    );
    let sun_up = sky.sun_altitude > 0.0;
    let visibility = match (sun_up, cam_q.single()) {
        (true, Ok((camera, cam))) => {
            let origin = cam.translation();
            let sun_dir = sun_direction(sky.hour);
            // The sky sphere lies past the far plane, which world_to_viewport rejects; any point
            // on the sun ray projects to the same pixel.
            let sun_px = camera.world_to_viewport(cam, origin + sun_dir * SUN_PROJECTION_DISTANCE);
            match (sun_px, camera.logical_viewport_size()) {
                (Ok(sun_px), Some(viewport)) => {
                    let taps = sun_box_taps(sun_px, viewport, |px| {
                        camera.viewport_to_world(cam, px).ok().map(|r| *r.direction)
                    });
                    let cone = sun_box_cone(sun_dir, &taps);
                    // ViewVisibility mirrors the depth test: only actors drawn last frame
                    // occlude (culled, hidden, and first-person-self meshes do not).
                    let actors: Vec<ActorOccluder> = actor_q
                        .iter()
                        .filter(|(_, _, vis)| vis.get())
                        .filter_map(|(gt, aabb, _)| {
                            actor_sun_occluder(&gt.affine(), aabb, origin, sun_dir, cone, reach)
                        })
                        .collect();
                    sun_visibility_target(zone_bvh.0.as_ref(), &actors, origin, &taps, reach)
                }
                // The sun is behind the eye or the view has no size yet.
                _ => 0.0,
            }
        }
        _ => 1.0,
    };
    if visibility != occlusion.visibility {
        occlusion.visibility = visibility;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::f32::consts::TAU;

    const NOON_HOUR: f32 = 12.0;

    // A mid-range DAT max_fog_dist_landscape, standing in for an outdoor zone.
    const TEST_FOG_VISIBILITY: f32 = 1200.0;

    /// A zone authored to draw past its own fog, as Lower Jeuno is at noon.
    const TEST_ZONE_DRAW_DISTANCE: f32 = 1000.0;

    const TEST_VIEWPORT: Vec2 = Vec2::new(1280.0, 720.0);
    const TEST_FOV_Y_RAD: f32 = TAU / 6.0;

    /// What update_sun_occlusion_system passes in that zone at the vanilla multiplier.
    fn default_reach() -> f32 {
        occlusion_reach(TEST_ZONE_DRAW_DISTANCE, Some(TEST_FOG_VISIBILITY))
    }

    fn sun_basis(sun_dir: Vec3) -> (Vec3, Vec3) {
        let right = sun_dir.cross(Vec3::Y).try_normalize().unwrap_or(Vec3::X);
        (right, right.cross(sun_dir))
    }

    /// Box taps for a pinhole camera looking straight at the sun from a 1280x720 viewport.
    fn centred_taps(sun_dir: Vec3) -> [Option<Vec3>; SUN_BOX_TAP_COUNT] {
        taps_at(sun_dir, TEST_VIEWPORT / 2.0)
    }

    fn taps_at(sun_dir: Vec3, sun_px: Vec2) -> [Option<Vec3>; SUN_BOX_TAP_COUNT] {
        let (right, up) = sun_basis(sun_dir);
        let focal_px = TEST_VIEWPORT.y / 2.0 / (TEST_FOV_Y_RAD / 2.0).tan();
        sun_box_taps(sun_px, TEST_VIEWPORT, |px| {
            let d = (px - sun_px) / focal_px;
            Some((sun_dir + right * d.x - up * d.y).normalize())
        })
    }

    /// The box's half height as a world length at `dist` along the sun ray.
    fn box_half_height_at(dist: f32) -> f32 {
        let focal_px = TEST_VIEWPORT.y / 2.0 / (TEST_FOV_Y_RAD / 2.0).tan();
        dist * SUN_BOX_HALF_PX.y / focal_px
    }

    fn visibility(bvh: Option<&CollisionBvh>, actors: &[ActorOccluder], sun_dir: Vec3) -> f32 {
        sun_visibility_target(
            bvh,
            actors,
            Vec3::ZERO,
            &centred_taps(sun_dir),
            default_reach(),
        )
    }

    // A plane covering the half of the box on the camera's left, its edge `cut_offset` left of
    // the sun.
    fn plane_left_half_cover(
        sun_dir: Vec3,
        dist: f32,
        cut_offset: f32,
        size: f32,
    ) -> Vec<[Vec3; 3]> {
        let (n, t) = sun_basis(sun_dir);
        let centre = sun_dir * dist - n * (size + cut_offset);
        let a = centre + (-n - t) * size;
        let b = centre + (n - t) * size;
        let c = centre + (n + t) * size;
        let d = centre + (-n + t) * size;
        vec![[a, b, c], [a, c, d]]
    }

    fn wall_quad(centre: Vec3, facing: Vec3, half_extent: f32) -> Vec<[Vec3; 3]> {
        let (right, up) = sun_basis(facing);
        // Asymmetric nudge so no ray lands exactly on the shared diagonal edge
        // of the two triangles.
        let centre = centre + (right * 0.05 + up * 0.03) * half_extent;
        let a = centre + (-right - up) * half_extent;
        let b = centre + (right - up) * half_extent;
        let c = centre + (right + up) * half_extent;
        let d = centre + (-right + up) * half_extent;
        vec![[a, b, c], [a, c, d]]
    }

    #[test]
    fn wall_between_camera_and_sun_fully_occludes() {
        let sun_dir = sun_direction(NOON_HOUR);
        let bvh = CollisionBvh::from_world_triangles(wall_quad(sun_dir * 10.0, sun_dir, 50.0));
        assert_eq!(visibility(Some(&bvh), &[], sun_dir), 0.0);
    }

    #[test]
    fn wall_away_from_the_sun_path_is_fully_visible() {
        let sun_dir = sun_direction(NOON_HOUR);
        let bvh = CollisionBvh::from_world_triangles(wall_quad(-sun_dir * 10.0, sun_dir, 50.0));
        assert_eq!(visibility(Some(&bvh), &[], sun_dir), 1.0);
    }

    // Collision the player cannot see is not drawn, so it does not occlude. Both walls sit
    // inside SKY_RADIUS so the sun's own sphere is not what rejects the far one.
    #[test]
    fn geometry_beyond_the_rendered_draw_distance_does_not_occlude() {
        let sun_dir = sun_direction(NOON_HOUR);
        let far_dist = TEST_FOG_VISIBILITY * 2.0;
        assert!(far_dist < SKY_RADIUS);
        let far = CollisionBvh::from_world_triangles(wall_quad(sun_dir * far_dist, sun_dir, 200.0));
        assert_eq!(visibility(Some(&far), &[], sun_dir), 1.0);

        let near = CollisionBvh::from_world_triangles(wall_quad(
            sun_dir * (TEST_FOG_VISIBILITY * 0.5),
            sun_dir,
            200.0,
        ));
        assert_eq!(visibility(Some(&near), &[], sun_dir), 0.0);
    }

    #[test]
    fn the_reach_is_bounded_by_what_is_drawn() {
        assert_eq!(
            default_reach(),
            TEST_FOG_VISIBILITY,
            "fog must bound the ray in a zone drawn past it"
        );
        assert!(
            default_reach() < SKY_RADIUS,
            "the reach must be shorter than the sun's own sphere"
        );
        assert!(
            occlusion_reach(DrawDistance::default().world, Some(TEST_FOG_VISIBILITY))
                < TEST_FOG_VISIBILITY,
            "before a zone record resolves, the fallback draw distance bounds the ray"
        );

        let cave_draw_distance = 120.0;
        assert_eq!(
            occlusion_reach(cave_draw_distance, None),
            cave_draw_distance * MMB_LOAD_DISTANCE_MARGIN,
            "with no weather record the spawn radius bounds the ray"
        );
        assert_eq!(
            occlusion_reach(f32::MAX, None),
            SKY_RADIUS,
            "geometry past the sun billboard cannot occlude it"
        );
    }

    // Pins the fog contract: the reach a shipping session uses is the distance the emitter
    // (weather.rs apply_zone_weather) hands FogFalloff, not a re-derived copy.
    #[test]
    fn the_reach_fog_bound_is_the_emitters_visibility_distance() {
        let rec = ffxi_dat::weather::WeatherRecord {
            max_fog_dist_landscape: TEST_FOG_VISIBILITY,
            ..Default::default()
        };
        assert_eq!(
            occlusion_reach(
                TEST_ZONE_DRAW_DISTANCE,
                Some(kuluu_render::weather::fog_visibility_dist(
                    &rec,
                    ffxi_dat::mzb::RETAIL_DRAW_DISTANCE_SCALE,
                )),
            ),
            default_reach(),
            "the fog bound must be the emitter's visibility distance, not a local copy"
        );
    }

    #[test]
    fn the_box_is_80_by_45_pixels_at_720_and_scales_with_height() {
        for scale in [1.0_f32, 1.5] {
            let viewport = TEST_VIEWPORT * scale;
            let sun_px = viewport / 2.0;
            let mut points = Vec::new();
            sun_box_taps(sun_px, viewport, |px| {
                points.push(px);
                Some(Vec3::Z)
            });
            assert_eq!(points.len(), SUN_BOX_TAP_COUNT);
            let (min, max) = points
                .iter()
                .fold((sun_px, sun_px), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
            let cell = Vec2::new(80.0 / 16.0, 45.0 / 9.0) * scale;
            let extent = max - min + cell;
            assert!(
                extent.abs_diff_eq(Vec2::new(80.0, 45.0) * scale, 1e-3),
                "box extent {extent} at scale {scale}"
            );
            assert!(
                ((min + max) / 2.0).abs_diff_eq(sun_px, 1e-3),
                "box is not centred"
            );
        }
    }

    // Clipping belongs to the flare pass, so only on-screen taps are ray-tested and an
    // unoccluded half-clipped box reads fully visible here.
    #[test]
    fn only_on_screen_taps_are_ray_tested() {
        let sun_dir = sun_direction(NOON_HOUR);
        let half_off = taps_at(sun_dir, Vec2::new(0.0, TEST_VIEWPORT.y / 2.0));
        assert_eq!(half_off.iter().flatten().count(), SUN_BOX_TAP_COUNT / 2);
        let vis = sun_visibility_target(None, &[], Vec3::ZERO, &half_off, default_reach());
        assert_eq!(vis, 1.0);

        let gone = taps_at(sun_dir, Vec2::new(-50.0, TEST_VIEWPORT.y / 2.0));
        assert!(gone.iter().all(Option::is_none));
        assert_eq!(
            sun_visibility_target(None, &[], Vec3::ZERO, &gone, default_reach()),
            1.0
        );
    }

    #[test]
    fn a_wall_covering_half_the_box_gives_a_half_area_fraction() {
        let sun_dir = sun_direction(NOON_HOUR);
        let wall_dist = 100.0;
        let half_height = box_half_height_at(wall_dist);
        let bvh = CollisionBvh::from_world_triangles(plane_left_half_cover(
            sun_dir,
            wall_dist,
            half_height * 0.01,
            half_height * 20.0,
        ));
        assert_eq!(visibility(Some(&bvh), &[], sun_dir), 0.5);
    }

    // An occluder smaller than the box dims the flare instead of hiding it, so a ridge crossing
    // the sun slides the flare down rather than flipping it.
    #[test]
    fn a_wall_smaller_than_the_box_only_dims_the_flare() {
        let sun_dir = sun_direction(NOON_HOUR);
        let wall_dist = 100.0;
        let bvh = CollisionBvh::from_world_triangles(wall_quad(
            sun_dir * wall_dist,
            sun_dir,
            box_half_height_at(wall_dist) * 0.4,
        ));
        let vis = visibility(Some(&bvh), &[], sun_dir);
        assert!(
            vis > 0.5 && vis < 1.0,
            "sub-box occluder should dim, got {vis}"
        );
    }

    fn cube_occluder(center: Vec3, half: f32, rot: Quat, sun_dir: Vec3) -> Option<ActorOccluder> {
        actor_sun_occluder(
            &Affine3A::from_scale_rotation_translation(Vec3::ONE, rot, center),
            &Aabb::from_min_max(Vec3::splat(-half), Vec3::splat(half)),
            Vec3::ZERO,
            sun_dir,
            sun_box_cone(sun_dir, &centred_taps(sun_dir)),
            default_reach(),
        )
    }

    // Occlusion must hold with no zone BVH; the rotation exercises the OBB local-space slab path.
    #[test]
    fn an_actor_covering_the_box_fully_occludes() {
        let sun_dir = sun_direction(NOON_HOUR);
        let rot = Quat::from_axis_angle(sun_dir, TAU / 10.0) * Quat::from_rotation_y(TAU / 12.0);
        let occ = cube_occluder(sun_dir * 5.0, 1.0, rot, sun_dir)
            .expect("a box on the sun ray must survive the corridor prefilter");
        assert_eq!(visibility(None, &[occ], sun_dir), 0.0);
    }

    #[test]
    fn an_actor_behind_the_camera_is_prefiltered_out() {
        let sun_dir = sun_direction(NOON_HOUR);
        assert!(cube_occluder(-sun_dir * 5.0, 1.0, Quat::IDENTITY, sun_dir).is_none());
    }

    #[test]
    fn an_actor_off_the_sun_corridor_is_prefiltered_out() {
        let sun_dir = sun_direction(NOON_HOUR);
        let (right, _) = sun_basis(sun_dir);
        assert!(
            cube_occluder(sun_dir * 5.0 + right * 10.0, 1.0, Quat::IDENTITY, sun_dir).is_none()
        );
    }

    // A body part at the box edge still survives the corridor prefilter, so a character
    // entering the box from the side dims the flare as it does in the reference.
    #[test]
    fn an_actor_part_at_the_box_edge_only_dims_the_flare() {
        let sun_dir = sun_direction(NOON_HOUR);
        let (right, _) = sun_basis(sun_dir);
        let dist = 100.0;
        let half_height = box_half_height_at(dist);
        let occ = cube_occluder(
            sun_dir * dist + right * half_height * 1.6,
            half_height * 0.3,
            Quat::IDENTITY,
            sun_dir,
        )
        .expect("an edge part must survive the corridor prefilter");
        let vis = visibility(None, &[occ], sun_dir);
        assert!(
            vis > 0.5 && vis < 1.0,
            "edge actor part should dim, got {vis}"
        );
    }
}
