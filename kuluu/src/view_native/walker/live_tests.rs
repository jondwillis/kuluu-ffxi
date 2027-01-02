//! Live matrices: drive [`step`] headless against real
//! `MzbCollisionGeometry` built from synthetic blocks — no App, no physics
//! world. The builders are the ones that lived in dat_mzb's
//! `wall_collision_tests`; the assertions are re-pinned for the single-
//! authority walker: final height, zero dy sign reversals on a flight, and a
//! bounded second difference of y (the same two numbers FieldDebug shows).
//!
//! The `research/` and XIM citations in this file record history, not authority.
//! `docs/reference-citation-actors-walker-contracts.json` maps the audited ones to evidence or an open question.

use bevy::math::{Vec2, Vec3};
use ffxi_dat::mzb::NO_SUB_AREA_LINK;
use kuluu_render::dat_mzb::{MzbCollisionBlock, MzbCollisionGeometry};

use super::consts::{FallModel, STEP_MAX};
use super::obstacles::{DoorObstacle, MobObstacle, ObstacleSet};
use super::step::step;
use super::{HorizontalOutcome, VerticalDecision, Walker};

/// Geometry builders (ported from dat_mzb's wall_collision_tests). The
/// longest trace covers 100 yalms; keep its landing inside the fixture.
const TEST_FLOOR_EXTENT: f32 = 128.0;

fn quad(b: &mut MzbCollisionBlock, v: [Vec3; 4], n: Vec3, link: u32) {
    let i0 = b.positions.len() as u32;
    b.positions.extend_from_slice(&v);
    b.indices
        .extend_from_slice(&[i0, i0 + 1, i0 + 2, i0, i0 + 2, i0 + 3]);
    b.tri_normals.extend_from_slice(&[n, n]);
    b.tri_sub_area.extend_from_slice(&[link, link]);
}

fn staircase(steps: usize, d: f32, r: f32, balustrades: bool) -> MzbCollisionGeometry {
    staircase_width(steps, d, r, balustrades, 3.0)
}

fn staircase_width(
    steps: usize,
    d: f32,
    r: f32,
    balustrades: bool,
    half_width: f32,
) -> MzbCollisionGeometry {
    let mut b = MzbCollisionBlock::default();
    quad(
        &mut b,
        [
            Vec3::new(-TEST_FLOOR_EXTENT, 0.0, -half_width),
            Vec3::new(0.0, 0.0, -half_width),
            Vec3::new(0.0, 0.0, half_width),
            Vec3::new(-TEST_FLOOR_EXTENT, 0.0, half_width),
        ],
        Vec3::Y,
        NO_SUB_AREA_LINK,
    );
    for i in 0..steps {
        let x0 = i as f32 * d;
        let y0 = i as f32 * r;
        let y1 = y0 + r;
        quad(
            &mut b,
            [
                Vec3::new(x0, y0, -half_width),
                Vec3::new(x0, y0, half_width),
                Vec3::new(x0, y1, half_width),
                Vec3::new(x0, y1, -half_width),
            ],
            Vec3::new(-1.0, 0.0, 0.0),
            NO_SUB_AREA_LINK,
        );
        quad(
            &mut b,
            [
                Vec3::new(x0, y1, -half_width),
                Vec3::new(x0 + d, y1, -half_width),
                Vec3::new(x0 + d, y1, half_width),
                Vec3::new(x0, y1, half_width),
            ],
            Vec3::Y,
            NO_SUB_AREA_LINK,
        );
    }
    let xt = steps as f32 * d;
    let yt = steps as f32 * r;
    quad(
        &mut b,
        [
            Vec3::new(xt, yt, -half_width),
            Vec3::new(xt + TEST_FLOOR_EXTENT, yt, -half_width),
            Vec3::new(xt + TEST_FLOOR_EXTENT, yt, half_width),
            Vec3::new(xt, yt, half_width),
        ],
        Vec3::Y,
        NO_SUB_AREA_LINK,
    );
    if balustrades {
        let sl = (d * d + r * r).sqrt();
        for zed in [3.0f32, -3.0] {
            let nn = Vec3::new(0.0, 0.0, -zed.signum());
            quad(
                &mut b,
                [
                    Vec3::new(-2.0, 0.0, zed),
                    Vec3::new(xt + 2.0, yt, zed),
                    Vec3::new(xt + 2.0, yt + 1.2, zed),
                    Vec3::new(-2.0, 1.2, zed),
                ],
                nn,
                NO_SUB_AREA_LINK,
            );
            let sn = Vec3::new(-r / sl, d / sl, 0.0);
            quad(
                &mut b,
                [
                    Vec3::new(0.0, 0.0, zed - 0.2 * zed.signum()),
                    Vec3::new(xt, yt, zed - 0.2 * zed.signum()),
                    Vec3::new(xt + 0.3, yt, zed - 0.2 * zed.signum()),
                    Vec3::new(0.3, 0.0, zed - 0.2 * zed.signum()),
                ],
                sn,
                NO_SUB_AREA_LINK,
            );
        }
    }
    MzbCollisionGeometry::from_block(b)
}

fn flat_with_wall(wall_x: f32, height: f32, link: u32) -> MzbCollisionGeometry {
    let mut b = MzbCollisionBlock::default();
    quad(
        &mut b,
        [
            Vec3::new(-TEST_FLOOR_EXTENT, 0.0, -10.0),
            Vec3::new(TEST_FLOOR_EXTENT, 0.0, -10.0),
            Vec3::new(TEST_FLOOR_EXTENT, 0.0, 10.0),
            Vec3::new(-TEST_FLOOR_EXTENT, 0.0, 10.0),
        ],
        Vec3::Y,
        NO_SUB_AREA_LINK,
    );
    quad(
        &mut b,
        [
            Vec3::new(wall_x, 0.0, -10.0),
            Vec3::new(wall_x, 0.0, 10.0),
            Vec3::new(wall_x, height, 10.0),
            Vec3::new(wall_x, height, -10.0),
        ],
        Vec3::new(-1.0, 0.0, 0.0),
        link,
    );
    MzbCollisionGeometry::from_block(b)
}

fn parapet_platform(wall_x: f32, wall_h: f32, plat_y: f32) -> MzbCollisionGeometry {
    let mut b = MzbCollisionBlock::default();
    quad(
        &mut b,
        [
            Vec3::new(-TEST_FLOOR_EXTENT, 0.0, -10.0),
            Vec3::new(wall_x, 0.0, -10.0),
            Vec3::new(wall_x, 0.0, 10.0),
            Vec3::new(-TEST_FLOOR_EXTENT, 0.0, 10.0),
        ],
        Vec3::Y,
        NO_SUB_AREA_LINK,
    );
    quad(
        &mut b,
        [
            Vec3::new(wall_x, 0.0, -10.0),
            Vec3::new(wall_x, 0.0, 10.0),
            Vec3::new(wall_x, wall_h, 10.0),
            Vec3::new(wall_x, wall_h, -10.0),
        ],
        Vec3::new(-1.0, 0.0, 0.0),
        NO_SUB_AREA_LINK,
    );
    quad(
        &mut b,
        [
            Vec3::new(wall_x, plat_y, -10.0),
            Vec3::new(TEST_FLOOR_EXTENT, plat_y, -10.0),
            Vec3::new(TEST_FLOOR_EXTENT, plat_y, 10.0),
            Vec3::new(wall_x, plat_y, 10.0),
        ],
        Vec3::Y,
        NO_SUB_AREA_LINK,
    );
    MzbCollisionGeometry::from_block(b)
}

fn ramp(from_x: f32, to_x: f32, top_y: f32) -> MzbCollisionGeometry {
    let mut b = MzbCollisionBlock::default();
    quad(
        &mut b,
        [
            Vec3::new(-TEST_FLOOR_EXTENT, 0.0, -6.0),
            Vec3::new(from_x, 0.0, -6.0),
            Vec3::new(from_x, 0.0, 6.0),
            Vec3::new(-TEST_FLOOR_EXTENT, 0.0, 6.0),
        ],
        Vec3::Y,
        NO_SUB_AREA_LINK,
    );
    let run = to_x - from_x;
    let l = (run * run + top_y * top_y).sqrt();
    let n = Vec3::new(-top_y / l, run / l, 0.0);
    quad(
        &mut b,
        [
            Vec3::new(from_x, 0.0, -6.0),
            Vec3::new(to_x, top_y, -6.0),
            Vec3::new(to_x, top_y, 6.0),
            Vec3::new(from_x, 0.0, 6.0),
        ],
        n,
        NO_SUB_AREA_LINK,
    );
    quad(
        &mut b,
        [
            Vec3::new(to_x, top_y, -6.0),
            Vec3::new(to_x + TEST_FLOOR_EXTENT, top_y, -6.0),
            Vec3::new(to_x + TEST_FLOOR_EXTENT, top_y, 6.0),
            Vec3::new(to_x, top_y, 6.0),
        ],
        Vec3::Y,
        NO_SUB_AREA_LINK,
    );
    MzbCollisionGeometry::from_block(b)
}

fn corridor(gap: f32) -> MzbCollisionGeometry {
    let mut b = MzbCollisionBlock::default();
    quad(
        &mut b,
        [
            Vec3::new(-TEST_FLOOR_EXTENT, 0.0, -10.0),
            Vec3::new(TEST_FLOOR_EXTENT, 0.0, -10.0),
            Vec3::new(TEST_FLOOR_EXTENT, 0.0, 10.0),
            Vec3::new(-TEST_FLOOR_EXTENT, 0.0, 10.0),
        ],
        Vec3::Y,
        NO_SUB_AREA_LINK,
    );
    let h = gap / 2.0;
    quad(
        &mut b,
        [
            Vec3::new(2.0, 0.0, h),
            Vec3::new(3.0, 0.0, h),
            Vec3::new(3.0, 2.5, h),
            Vec3::new(2.0, 2.5, h),
        ],
        Vec3::new(0.0, 0.0, -1.0),
        NO_SUB_AREA_LINK,
    );
    quad(
        &mut b,
        [
            Vec3::new(2.0, 0.0, -h),
            Vec3::new(3.0, 0.0, -h),
            Vec3::new(3.0, 2.5, -h),
            Vec3::new(2.0, 2.5, -h),
        ],
        Vec3::new(0.0, 0.0, 1.0),
        NO_SUB_AREA_LINK,
    );
    MzbCollisionGeometry::from_block(b)
}

/// The Bastok Mines stair as measured: a level-0 terrace slab that
/// continues UNDER the treads — the geometry the free-move + column-snap stub
/// clipped through.
fn stair_with_ground_under(steps: usize, d: f32, r: f32) -> MzbCollisionGeometry {
    let mut b = MzbCollisionBlock::default();
    quad(
        &mut b,
        [
            Vec3::new(-TEST_FLOOR_EXTENT, 0.0, -3.0),
            Vec3::new(steps as f32 * d + 5.0, 0.0, -3.0),
            Vec3::new(steps as f32 * d + 5.0, 0.0, 3.0),
            Vec3::new(-TEST_FLOOR_EXTENT, 0.0, 3.0),
        ],
        Vec3::Y,
        NO_SUB_AREA_LINK,
    );
    for i in 0..steps {
        let x0 = i as f32 * d;
        let y0 = i as f32 * r;
        let y1 = y0 + r;
        quad(
            &mut b,
            [
                Vec3::new(x0, y0, -3.0),
                Vec3::new(x0, y0, 3.0),
                Vec3::new(x0, y1, 3.0),
                Vec3::new(x0, y1, -3.0),
            ],
            Vec3::new(-1.0, 0.0, 0.0),
            NO_SUB_AREA_LINK,
        );
        quad(
            &mut b,
            [
                Vec3::new(x0, y1, -3.0),
                Vec3::new(x0 + d, y1, -3.0),
                Vec3::new(x0 + d, y1, 3.0),
                Vec3::new(x0, y1, 3.0),
            ],
            Vec3::Y,
            NO_SUB_AREA_LINK,
        );
    }
    let xt = steps as f32 * d;
    let yt = steps as f32 * r;
    quad(
        &mut b,
        [
            Vec3::new(xt, yt, -3.0),
            Vec3::new(xt + TEST_FLOOR_EXTENT, yt, -3.0),
            Vec3::new(xt + TEST_FLOOR_EXTENT, yt, 3.0),
            Vec3::new(xt, yt, 3.0),
        ],
        Vec3::Y,
        NO_SUB_AREA_LINK,
    );
    MzbCollisionGeometry::from_block(b)
}

/// The hole / ledge / nosing builders.
///
/// Flat floor at y=0 with a vertical drop of `drop` at x = edge_x.
fn ledge(edge_x: f32, drop: f32) -> MzbCollisionGeometry {
    let mut b = MzbCollisionBlock::default();
    quad(
        &mut b,
        [
            Vec3::new(-TEST_FLOOR_EXTENT, 0.0, -6.0),
            Vec3::new(edge_x, 0.0, -6.0),
            Vec3::new(edge_x, 0.0, 6.0),
            Vec3::new(-TEST_FLOOR_EXTENT, 0.0, 6.0),
        ],
        Vec3::Y,
        NO_SUB_AREA_LINK,
    );
    quad(
        &mut b,
        [
            Vec3::new(edge_x, -drop, -6.0),
            Vec3::new(TEST_FLOOR_EXTENT, -drop, -6.0),
            Vec3::new(TEST_FLOOR_EXTENT, -drop, 6.0),
            Vec3::new(edge_x, -drop, 6.0),
        ],
        Vec3::Y,
        NO_SUB_AREA_LINK,
    );
    quad(
        &mut b,
        [
            Vec3::new(edge_x, -drop, -6.0),
            Vec3::new(edge_x, 0.0, -6.0),
            Vec3::new(edge_x, 0.0, 6.0),
            Vec3::new(edge_x, -drop, 6.0),
        ],
        Vec3::new(1.0, 0.0, 0.0),
        NO_SUB_AREA_LINK,
    );
    MzbCollisionGeometry::from_block(b)
}

/// Flat floor at y=0 with a gap of `width` centered on x = center_x; an
/// optional lower floor `depth` below the gap (None = open hole).
fn hole(center_x: f32, width: f32, depth: Option<f32>) -> MzbCollisionGeometry {
    let lo = center_x - width / 2.0;
    let hi = center_x + width / 2.0;
    let mut b = MzbCollisionBlock::default();
    quad(
        &mut b,
        [
            Vec3::new(-TEST_FLOOR_EXTENT, 0.0, -6.0),
            Vec3::new(lo, 0.0, -6.0),
            Vec3::new(lo, 0.0, 6.0),
            Vec3::new(-TEST_FLOOR_EXTENT, 0.0, 6.0),
        ],
        Vec3::Y,
        NO_SUB_AREA_LINK,
    );
    quad(
        &mut b,
        [
            Vec3::new(hi, 0.0, -6.0),
            Vec3::new(TEST_FLOOR_EXTENT, 0.0, -6.0),
            Vec3::new(TEST_FLOOR_EXTENT, 0.0, 6.0),
            Vec3::new(hi, 0.0, 6.0),
        ],
        Vec3::Y,
        NO_SUB_AREA_LINK,
    );
    if let Some(depth) = depth {
        quad(
            &mut b,
            [
                Vec3::new(lo, -depth, -6.0),
                Vec3::new(TEST_FLOOR_EXTENT, -depth, -6.0),
                Vec3::new(TEST_FLOOR_EXTENT, -depth, 6.0),
                Vec3::new(lo, -depth, 6.0),
            ],
            Vec3::Y,
            NO_SUB_AREA_LINK,
        );
    }
    MzbCollisionGeometry::from_block(b)
}

/// A flight with a 0.15-wide x 0.05-tall lip on every tread edge: the live
/// version of the nosing case (the lip filter must ignore it).
fn nosing_flight(steps: usize, d: f32, r: f32) -> MzbCollisionGeometry {
    let mut b = MzbCollisionBlock::default();
    quad(
        &mut b,
        [
            Vec3::new(-TEST_FLOOR_EXTENT, 0.0, -3.0),
            Vec3::new(0.0, 0.0, -3.0),
            Vec3::new(0.0, 0.0, 3.0),
            Vec3::new(-TEST_FLOOR_EXTENT, 0.0, 3.0),
        ],
        Vec3::Y,
        NO_SUB_AREA_LINK,
    );
    for i in 0..steps {
        let x0 = i as f32 * d;
        let y0 = i as f32 * r;
        let y1 = y0 + r;
        quad(
            &mut b,
            [
                Vec3::new(x0, y0, -3.0),
                Vec3::new(x0, y0, 3.0),
                Vec3::new(x0, y1, 3.0),
                Vec3::new(x0, y1, -3.0),
            ],
            Vec3::new(-1.0, 0.0, 0.0),
            NO_SUB_AREA_LINK,
        );
        quad(
            &mut b,
            [
                Vec3::new(x0, y1, -3.0),
                Vec3::new(x0 + d, y1, -3.0),
                Vec3::new(x0 + d, y1, 3.0),
                Vec3::new(x0, y1, 3.0),
            ],
            Vec3::Y,
            NO_SUB_AREA_LINK,
        );
        quad(
            &mut b,
            [
                Vec3::new(x0, y1 + 0.05, -3.0),
                Vec3::new(x0 + 0.15, y1 + 0.05, -3.0),
                Vec3::new(x0 + 0.15, y1 + 0.05, 3.0),
                Vec3::new(x0, y1 + 0.05, 3.0),
            ],
            Vec3::Y,
            NO_SUB_AREA_LINK,
        );
    }
    let xt = steps as f32 * d;
    let yt = steps as f32 * r;
    quad(
        &mut b,
        [
            Vec3::new(xt, yt, -3.0),
            Vec3::new(xt + TEST_FLOOR_EXTENT, yt, -3.0),
            Vec3::new(xt + TEST_FLOOR_EXTENT, yt, 3.0),
            Vec3::new(xt, yt, 3.0),
        ],
        Vec3::Y,
        NO_SUB_AREA_LINK,
    );
    MzbCollisionGeometry::from_block(b)
}

/// Obstacle builders: door_leaf / mob_circle.
fn door_tri(v: [Vec3; 4]) -> ([Vec3; 3], Vec3) {
    let n = (v[1] - v[0]).cross(v[2] - v[0]).normalize();
    ([v[0], v[1], v[2]], n)
}

fn door_bounds(tris: &[([Vec3; 3], Vec3)]) -> (Vec3, Vec3) {
    let mut min = Vec3::INFINITY;
    let mut max = Vec3::NEG_INFINITY;
    for (v, _) in tris {
        for p in v.iter() {
            min = min.min(*p);
            max = max.max(*p);
        }
    }
    (min, max)
}

/// A closed door leaf standing at x = wall_x: a wall for the sweep.
fn door_wall(wall_x: f32) -> ObstacleSet {
    let v = [
        Vec3::new(wall_x, 0.0, -1.0),
        Vec3::new(wall_x, 0.0, 1.0),
        Vec3::new(wall_x, 3.0, 1.0),
        Vec3::new(wall_x, 3.0, -1.0),
    ];
    let tris = vec![door_tri(v), door_tri([v[0], v[2], v[3], v[0]])];
    let (min, max) = door_bounds(&tris);
    ObstacleSet {
        doors: vec![DoorObstacle {
            tris,
            min,
            max,
            section: None,
        }],
        mobs: Vec::new(),
        ..Default::default()
    }
}

/// A closed drawbridge deck at y = deck_y spanning x in [x0, x1]: a floor for
/// the column probe (up-facing door faces are not walls).
fn drawbridge(x0: f32, x1: f32, deck_y: f32) -> ObstacleSet {
    let v = [
        Vec3::new(x0, deck_y, 3.0),
        Vec3::new(x1, deck_y, 3.0),
        Vec3::new(x1, deck_y, -3.0),
        Vec3::new(x0, deck_y, -3.0),
    ];
    let tris = vec![door_tri(v), door_tri([v[0], v[2], v[3], v[0]])];
    let (min, max) = door_bounds(&tris);
    ObstacleSet {
        doors: vec![DoorObstacle {
            tris,
            min,
            max,
            section: None,
        }],
        mobs: Vec::new(),
        ..Default::default()
    }
}

fn mob_circle(id: u32, cx: f32, cz: f32, radius: f32) -> ObstacleSet {
    ObstacleSet {
        doors: Vec::new(),
        mobs: vec![MobObstacle {
            id,
            center: Vec3::new(cx, 0.0, cz),
            radius,
        }],
        ..Default::default()
    }
}

/// Walk harness (wire coordinates at the boundary, like dispatch).
///
/// One headless walk through [`step`]: `secs` of input in unit wire direction
/// `dir` at `speed_yps`, fixed-rate `hz`. Records the wire position and the
/// vertical decision after every tick. The geometry is treated as ready:
/// these matrices exercise real floor behavior.
fn walk(
    geom: &MzbCollisionGeometry,
    obstacles: &ObstacleSet,
    start: (f32, f32, f32),
    dir: (f32, f32),
    secs: f32,
    hz: f32,
    speed_yps: f32,
) -> Vec<((f32, f32, f32), VerticalDecision)> {
    let dt = 1.0 / hz;
    let ticks = (secs * hz).round() as usize;
    let mut state = Walker::default();
    let (mut x, mut y, mut z) = start;
    let mut out = Vec::with_capacity(ticks);
    for _ in 0..ticks {
        let res = step(
            geom,
            obstacles,
            &mut state,
            x,
            y,
            z,
            dir.0 * speed_yps * dt,
            dir.1 * speed_yps * dt,
            speed_yps,
            dt,
            false,
            true,
        );
        x += res.dx;
        y += res.dy;
        z = res.feet_z;
        out.push(((x, y, z), res.decision));
    }
    out
}

/// [`walk`] with stop phases: each segment is (unit wire dir, move secs, stop
/// secs). Stop ticks run the vertical pass with zero input — exactly what
/// dispatch does on idle.
fn walk_with_stops(
    geom: &MzbCollisionGeometry,
    obstacles: &ObstacleSet,
    start: (f32, f32, f32),
    segments: &[(Vec2, f32, f32)],
    hz: f32,
    speed_yps: f32,
) -> Vec<((f32, f32, f32), VerticalDecision)> {
    let dt = 1.0 / hz;
    let mut state = Walker::default();
    let (mut x, mut y, mut z) = start;
    let mut out = Vec::new();
    for &(dir, move_secs, stop_secs) in segments {
        let ticks = |secs: f32| (secs * hz).round() as usize;
        for tick in 0..ticks(move_secs + stop_secs) {
            let moving = tick < ticks(move_secs);
            let (dx, dy) = if moving {
                (dir.x * speed_yps * dt, dir.y * speed_yps * dt)
            } else {
                (0.0, 0.0)
            };
            let res = step(
                geom, obstacles, &mut state, x, y, z, dx, dy, speed_yps, dt, false, true,
            );
            x += res.dx;
            y += res.dy;
            z = res.feet_z;
            out.push(((x, y, z), res.decision));
        }
    }
    out
}

fn ys(trace: &[((f32, f32, f32), VerticalDecision)]) -> Vec<f32> {
    trace.iter().map(|&((_, _, z), _)| -z).collect()
}

/// Sign flips of consecutive nonzero dy (FieldDebug::reversals' definition).
fn reversals(ys: &[f32]) -> u32 {
    let mut flips = 0u32;
    let mut last_sign = 0i8;
    for w in ys.windows(2) {
        let dy = w[1] - w[0];
        if dy.abs() <= super::consts::CHAIN_CEILING_EPS {
            continue;
        }
        let s = if dy > 0.0 { 1 } else { -1 };
        if last_sign != 0 && s != last_sign {
            flips += 1;
        }
        last_sign = s;
    }
    flips
}

/// Max |second difference| of y (FieldDebug::max_d2y's definition).
fn max_d2(ys: &[f32]) -> f32 {
    ys.windows(3)
        .map(|w| (w[2] - 2.0 * w[1] + w[0]).abs())
        .fold(0.0f32, f32::max)
}

/// A start, stop, or landing changes velocity in one tick.
fn d2_bound(r: f32, hz: f32) -> f32 {
    let speed = if r > STEP_MAX {
        FallModel::default().v_max
    } else {
        RUN
    };
    2.0 * speed / hz + super::consts::CHAIN_CEILING_EPS
}

/// 5.0 y/s — the production run speed.
const RUN: f32 =
    kuluu_session::state::move_speed_yps(kuluu_session::state::BASE_PACKET_SPEED, false);

/// Staircase matrices.
#[test]
fn stairs_ascend_matrix() {
    for hz in [60.0f32, 30.0] {
        for (r, d) in [
            (0.2, 0.25),
            (0.25, 0.3),
            (0.3, 0.4),
            (0.35, 0.5),
            (0.4, 0.4),
            (0.3, 0.9),
        ] {
            for bal in [false, true] {
                let g = staircase(12, d, r, bal);
                let t = walk(
                    &g,
                    &ObstacleSet::default(),
                    (-2.0, 0.0, 0.0),
                    (1.0, 0.0),
                    18.0,
                    hz,
                    RUN,
                );
                let (x, _y, z) = t.last().unwrap().0;
                let ys = ys(&t);
                assert!(
                    (-z - 12.0 * r).abs() < 0.05 && x > 12.0 * d,
                    "stuck ascending r={r} d={d} bal={bal} hz={hz}: x={x:.2} h={:.2}",
                    -z
                );
                assert_eq!(reversals(&ys), 0, "zig on ascent r={r} d={d} hz={hz}");
                assert!(
                    max_d2(&ys) < d2_bound(r, hz),
                    "jerk on ascent r={r} d={d} hz={hz}: {}",
                    max_d2(&ys)
                );
            }
        }
    }
}

#[test]
fn stairs_descend_matrix() {
    for hz in [60.0f32, 30.0] {
        for (r, d) in [(0.2, 0.25), (0.3, 0.4), (0.35, 0.5), (0.5, 0.5), (0.3, 0.9)] {
            for bal in [false, true] {
                let g = staircase(12, d, r, bal);
                let top = (12.0 * d + 3.0, 0.0, -(12.0 * r));
                let t = walk(&g, &ObstacleSet::default(), top, (-1.0, 0.0), 18.0, hz, RUN);
                let (x, _y, z) = t.last().unwrap().0;
                let ys = ys(&t);
                assert!(
                    (-z).abs() < 0.05 && x < -1.0,
                    "stuck descending r={r} d={d} bal={bal} hz={hz}: x={x:.2} h={:.2}",
                    -z
                );
                assert_eq!(reversals(&ys), 0, "zig on descent r={r} d={d} hz={hz}");
                assert!(
                    max_d2(&ys) < d2_bound(r, hz),
                    "jerk on descent r={r} d={d} hz={hz}: {}",
                    max_d2(&ys)
                );
            }
        }
    }
}

/// A flight whose risers exceed STEP_MAX cannot be climbed: the walker stops
/// at the foot of the first riser and does not gain height.
#[test]
fn riser_above_step_height_blocks_ascent() {
    let g = staircase(12, 0.5, 0.6, false);
    let t = walk(
        &g,
        &ObstacleSet::default(),
        (-2.0, 0.0, 0.0),
        (1.0, 0.0),
        8.0,
        60.0,
        RUN,
    );
    let (x, _y, z) = t.last().unwrap().0;
    assert!(
        x < -0.2 && z.abs() < 0.05,
        "blocked at the foot of the 0.6-riser flight: x={x:.3} h={z:.3}"
    );
}

/// The start sits flush against the first riser: the in-game spawn was ~0.35
/// yalms off it.
#[test]
fn stair_with_ground_under_climbs_and_never_dips_to_slab() {
    for (r, d) in [(0.26, 0.48), (0.35, 0.5)] {
        let g = stair_with_ground_under(8, d, r);
        let start_x = -super::consts::BODY_RADIUS + 0.05;
        let t = walk(
            &g,
            &ObstacleSet::default(),
            (start_x, 0.0, 0.0),
            (1.0, 0.0),
            18.0,
            60.0,
            RUN,
        );
        let ys = ys(&t);
        assert!(ys.iter().all(|&h| h >= -0.05), "dipped to the slab: {ys:?}");
        let (x, _y, z) = t.last().unwrap().0;
        assert!(
            (-z - 8.0 * r).abs() < 0.05 && x > 8.0 * d,
            "pinned at foot of buried stair r={r} d={d}: x={x:.2} h={:.3}",
            -z
        );
    }
}

#[test]
fn stair_with_ground_under_descends() {
    let (r, d) = (0.26f32, 0.48);
    let g = stair_with_ground_under(8, d, r);
    let top = (8.0 * d + 3.0, 0.0, -(8.0 * r));
    let t = walk(
        &g,
        &ObstacleSet::default(),
        top,
        (-1.0, 0.0),
        18.0,
        60.0,
        RUN,
    );
    let (x, _y, z) = t.last().unwrap().0;
    assert!(
        (-z).abs() < 0.05 && x < -1.0,
        "stuck descending buried stair: x={x:.2} h={:.3}",
        -z
    );
}

#[test]
fn nosing_flight_climbs_like_a_clean_one() {
    let g = nosing_flight(8, 0.4, 0.3);
    let t = walk(
        &g,
        &ObstacleSet::default(),
        (-2.0, 0.0, 0.0),
        (1.0, 0.0),
        15.0,
        60.0,
        RUN,
    );
    let ys = ys(&t);
    assert_eq!(reversals(&ys), 0, "nosing zig: {ys:?}");
    let (x, _y, z) = t.last().unwrap().0;
    assert!(
        (-z - 8.0 * 0.3).abs() < 0.05 && x > 8.0 * 0.4,
        "nosing flight: x={x:.2} h={:.2}",
        -z
    );
}

/// Walls / corners / corridors.
#[test]
fn tall_wall_blocks_with_standoff() {
    let g = flat_with_wall(2.0, 3.0, NO_SUB_AREA_LINK);
    let t = walk(
        &g,
        &ObstacleSet::default(),
        (-2.0, 0.0, 0.0),
        (1.0, 0.0),
        8.0,
        60.0,
        RUN,
    );
    let x = t.last().unwrap().0 .0;
    assert!(x < 2.0 - 0.35 && x > 2.0 - 0.65, "standoff: x={x:.3}");
}

/// The reference holds still against a flat wall while the key is held: its
/// position varied by under 0.02 in the head-on trace.
#[test]
fn head_on_wall_contact_holds_one_position() {
    for hz in [30.0, 60.0] {
        let g = flat_with_wall(2.0, 3.0, NO_SUB_AREA_LINK);
        let t = walk(
            &g,
            &ObstacleSet::default(),
            (-2.0, 0.0, 0.0),
            (1.0, 0.0),
            6.0,
            hz,
            RUN,
        );
        let held = &t[t.len() / 2..];
        let xs: Vec<f32> = held.iter().map(|(p, _)| p.0).collect();
        let (lo, hi) = xs
            .iter()
            .fold((f32::MAX, f32::MIN), |(lo, hi), &x| (lo.min(x), hi.max(x)));
        assert!(hi - lo <= 0.02, "{hz} Hz: x spans {lo:.3}..{hi:.3}");
    }
}

#[test]
fn fence_with_level_ground_behind_blocks() {
    let g = flat_with_wall(2.0, 0.7, NO_SUB_AREA_LINK);
    let t = walk(
        &g,
        &ObstacleSet::default(),
        (-2.0, 0.0, 0.0),
        (1.0, 0.0),
        8.0,
        60.0,
        RUN,
    );
    let (x, _y, z) = t.last().unwrap().0;
    assert!(x < 2.0, "fence held: x={x:.3}");
    assert!((-z).abs() < 0.01, "no phantom lift: h={:.3}", -z);
}

#[test]
fn parapet_lip_fronting_platform_blocks() {
    let g = parapet_platform(2.0, 1.0, 0.8);
    let t = walk(
        &g,
        &ObstacleSet::default(),
        (-2.0, 0.0, 0.0),
        (1.0, 0.0),
        8.0,
        60.0,
        RUN,
    );
    let (x, _y, z) = t.last().unwrap().0;
    assert!(x < 2.0, "lip held: x={x:.3}");
    assert!((-z).abs() < 0.01, "stayed low: h={:.3}", -z);
}

/// A flush riser at or below STEP_MAX is a step: climb it.
#[test]
fn flush_step_onto_platform_works() {
    for rise in [0.35, 0.5] {
        let g = parapet_platform(2.0, rise, rise);
        let t = walk(
            &g,
            &ObstacleSet::default(),
            (-2.0, 0.0, 0.0),
            (1.0, 0.0),
            8.0,
            60.0,
            RUN,
        );
        let (x, _y, z) = t.last().unwrap().0;
        assert!(
            x > 3.0 && (-z - rise).abs() < 0.05,
            "stepped up: x={x:.2} h={:.2}",
            -z
        );
    }
}

/// A flush riser ABOVE STEP_MAX is a wall, not a step: standoff, no climb.
#[test]
fn flush_riser_above_step_height_blocks() {
    let g = parapet_platform(2.0, 0.8, 0.8);
    let t = walk(
        &g,
        &ObstacleSet::default(),
        (-2.0, 0.0, 0.0),
        (1.0, 0.0),
        8.0,
        60.0,
        RUN,
    );
    let (x, _y, z) = t.last().unwrap().0;
    assert!(
        x < 2.0 - 0.35 && x > 2.0 - 0.65 && z.abs() < 0.05,
        "standoff at the tall riser: x={x:.3} h={z:.3}"
    );
}

#[test]
fn corridor_pass_and_block() {
    let t = walk(
        &corridor(1.2),
        &ObstacleSet::default(),
        (-2.0, 0.0, 0.0),
        (1.0, 0.0),
        8.0,
        60.0,
        RUN,
    );
    assert!(
        t.last().unwrap().0 .0 > 4.0,
        "1.2 gap passes: x={:.2}",
        t.last().unwrap().0 .0
    );

    let t = walk(
        &corridor(0.7),
        &ObstacleSet::default(),
        (-2.0, 0.0, 0.0),
        (1.0, 0.0),
        8.0,
        60.0,
        RUN,
    );
    assert!(
        t.last().unwrap().0 .0 < 2.0,
        "0.7 gap blocks: x={:.2}",
        t.last().unwrap().0 .0
    );
}

#[test]
fn corner_blocks_the_body() {
    let mut b = MzbCollisionBlock::default();
    quad(
        &mut b,
        [
            Vec3::new(-10.0, 0.0, -10.0),
            Vec3::new(10.0, 0.0, -10.0),
            Vec3::new(10.0, 0.0, 10.0),
            Vec3::new(-10.0, 0.0, 10.0),
        ],
        Vec3::Y,
        NO_SUB_AREA_LINK,
    );
    quad(
        &mut b,
        [
            Vec3::new(2.0, 0.0, 0.1),
            Vec3::new(2.0, 0.0, 10.0),
            Vec3::new(2.0, 3.0, 10.0),
            Vec3::new(2.0, 3.0, 0.1),
        ],
        Vec3::new(-1.0, 0.0, 0.0),
        NO_SUB_AREA_LINK,
    );
    let g = MzbCollisionGeometry::from_block(b);
    let t = walk(
        &g,
        &ObstacleSet::default(),
        (-2.0, 0.0, 0.0),
        (1.0, 0.0),
        6.0,
        60.0,
        RUN,
    );
    assert!(
        t.last().unwrap().0 .0 < 2.0 - 0.2,
        "corner caught body: x={:.2}",
        t.last().unwrap().0 .0
    );
}

/// The start sits embedded in the wall (body radius 0.4, face at x=2).
#[test]
fn embedded_start_recovers_and_never_tunnels() {
    let g = flat_with_wall(2.0, 3.0, NO_SUB_AREA_LINK);
    let t = walk(
        &g,
        &ObstacleSet::default(),
        (1.75, 0.0, 0.0),
        (1.0, 0.0),
        4.0,
        60.0,
        RUN,
    );
    assert!(
        t.last().unwrap().0 .0 < 2.0,
        "never crossed: x={:.3}",
        t.last().unwrap().0 .0
    );

    let t = walk(
        &g,
        &ObstacleSet::default(),
        (1.75, 0.0, 0.0),
        (-1.0, 0.0),
        2.0,
        60.0,
        RUN,
    );
    assert!(
        t.last().unwrap().0 .0 < 1.0,
        "walking away works: x={:.2}",
        t.last().unwrap().0 .0
    );
}

#[test]
fn suppressed_shell_is_walk_through() {
    let mut g = flat_with_wall(2.0, 3.0, 7);
    let t = walk(
        &g,
        &ObstacleSet::default(),
        (-2.0, 0.0, 0.0),
        (1.0, 0.0),
        4.0,
        60.0,
        RUN,
    );
    assert!(
        t.last().unwrap().0 .0 < 2.0,
        "blocks while unsuppressed: x={:.2}",
        t.last().unwrap().0 .0
    );

    g.set_suppressed(Some(7));
    let t = walk(
        &g,
        &ObstacleSet::default(),
        (-2.0, 0.0, 0.0),
        (1.0, 0.0),
        4.0,
        60.0,
        RUN,
    );
    assert!(
        t.last().unwrap().0 .0 > 4.0,
        "suppressed shell passes: x={:.2}",
        t.last().unwrap().0 .0
    );
}

/// Ramps / slopes.
#[test]
fn ramp_40_degrees_walks_up_free() {
    let top = 4.0 * (40f32.to_radians().tan());
    let g = ramp(2.0, 6.0, top);
    for hz in [60.0f32, 30.0] {
        let t = walk(
            &g,
            &ObstacleSet::default(),
            (-2.0, 0.0, 0.0),
            (1.0, 0.0),
            15.0,
            hz,
            RUN,
        );
        let ys = ys(&t);
        assert_eq!(reversals(&ys), 0, "zig on ramp hz={hz}");
        let (x, _y, z) = t.last().unwrap().0;
        assert!(
            x > 6.5 && (-z - top).abs() < 0.05,
            "ramp free hz={hz}: x={x:.2} h={:.2}",
            -z
        );
    }
}

/// A 65 degree face is a wall under the 45 degree rule: it blocks, and the
/// walker does not climb it.
#[test]
fn steep_65_degree_face_blocks() {
    let top = 4.0 * (65f32.to_radians().tan());
    let g = ramp(2.0, 6.0, top);
    let t = walk(
        &g,
        &ObstacleSet::default(),
        (-2.0, 0.0, 0.0),
        (1.0, 0.0),
        8.0,
        60.0,
        RUN,
    );
    let (x, _y, z) = t.last().unwrap().0;
    assert!(x < 2.5, "steep held: x={x:.2}");
    assert!(-z < 0.5, "did not climb: h={:.2}", -z);
}

/// The wall cutoff sits at 45 degrees (|normal.y| <= 0.708 is a wall): a 50
/// degree face blocks like the 65 degree one. Unverified lead
/// (`CollisionManager::InterpolatePosition`): is this the reference's cutoff?
#[test]
fn face_just_past_45_degrees_blocks_like_a_wall() {
    let top = 4.0 * (50f32.to_radians().tan());
    let g = ramp(2.0, 6.0, top);
    let t = walk(
        &g,
        &ObstacleSet::default(),
        (-2.0, 0.0, 0.0),
        (1.0, 0.0),
        8.0,
        60.0,
        RUN,
    );
    let (x, _y, z) = t.last().unwrap().0;
    assert!(x < 2.5, "50 degree face held: x={x:.2}");
    assert!(-z < 0.5, "did not climb: h={:.2}", -z);
}

/// Walking off a floor onto a bank too steep to stand on (the south edge of
/// Selbina's dock stairs, normal.y 0.35..0.6): the sweep does not stop the
/// body, because the face is below the feet, and the support probe finds no
/// floor-class hit, so the walker goes airborne. It must ride the bank down
/// to the floor below, without passing through it.
#[test]
fn steep_bank_descent_never_tunnels() {
    let deg = 55f32;
    let drop = 4.0 * deg.to_radians().tan();
    let g = ramp(0.0, 4.0, -drop);
    let t = walk(
        &g,
        &ObstacleSet::default(),
        (-2.0, 0.0, 0.0),
        (1.0, 0.0),
        6.0,
        60.0,
        RUN,
    );
    for ((x, _y, z), decision) in &t {
        let surface_h = if *x <= 0.0 {
            0.0
        } else if *x >= 4.0 {
            -drop
        } else {
            -x * deg.to_radians().tan()
        };
        assert!(
            -z >= surface_h - 1e-3,
            "below the bank at x={x:.2}: h={:.3} surface={surface_h:.3} ({decision:?})",
            -z
        );
    }
    let (x, _y, z) = t.last().unwrap().0;
    assert!(x > 4.5, "reached the lower floor: x={x:.2}");
    assert!(
        (-z - -drop).abs() < 0.05,
        "standing on the lower floor: h={:.2}",
        -z
    );
}

/// A 30 degree oblique wall: the slide keeps full speed along it — no stall,
/// and the walk covers the same ground as a straight one in the same time.
/// The wall runs from (4,-6) to (8,6), 30 degrees off the x axis; the walk
/// goes straight at its middle and slides along. The x advance over the slide
/// must stay a large fraction of free speed: sliding along a 30 degree wall
/// keeps cos(30) ~ 0.87 of the x component.
#[test]
fn oblique_wall_slide_keeps_full_speed() {
    let mut b = MzbCollisionBlock::default();
    quad(
        &mut b,
        [
            Vec3::new(-TEST_FLOOR_EXTENT, 0.0, -TEST_FLOOR_EXTENT),
            Vec3::new(TEST_FLOOR_EXTENT, 0.0, -TEST_FLOOR_EXTENT),
            Vec3::new(TEST_FLOOR_EXTENT, 0.0, TEST_FLOOR_EXTENT),
            Vec3::new(-TEST_FLOOR_EXTENT, 0.0, TEST_FLOOR_EXTENT),
        ],
        Vec3::Y,
        NO_SUB_AREA_LINK,
    );
    let a = Vec3::new(4.0, 0.0, -6.0);
    let c = Vec3::new(4.0 + 12.0 / 30_f32.to_radians().tan(), 0.0, 6.0);
    quad(
        &mut b,
        [a, c, c + Vec3::Y * 3.0, a + Vec3::Y * 3.0],
        (c - a).cross(Vec3::Y).normalize(),
        NO_SUB_AREA_LINK,
    );
    let g = MzbCollisionGeometry::from_block(b);
    let t = walk(
        &g,
        &ObstacleSet::default(),
        (-4.0, 0.0, -3.0),
        (1.0, 0.0),
        6.0,
        60.0,
        RUN,
    );
    let ys = ys(&t);
    assert_eq!(reversals(&ys), 0);
    let (x, _y, z) = t.last().unwrap().0;
    assert!(x > -4.0 + 0.6 * RUN * 6.0, "slide stalled: x={x:.2}");
    assert!((-z).abs() < 0.01, "no lift on the slide: h={:.3}", -z);
}

/// Falls / ledges / holes.
///
/// Walk off a ledge: Airborne under FallModel, lands on the lower floor
/// within one tick of the analytic time. The fall starts at the lip: the
/// first tick below the upper floor. Analytic landing: 0.5 g t^2 = 3
/// (pre-terminal at this height). After landing the height is flat (vy
/// resets).
#[test]
fn walk_off_a_ledge_falls_and_lands() {
    let g = ledge(2.0, 3.0);
    let t = walk(
        &g,
        &ObstacleSet::default(),
        (0.5, 0.0, 0.0),
        (1.0, 0.0),
        6.0,
        60.0,
        RUN,
    );
    let ys = ys(&t);
    let fall_start = t
        .iter()
        .position(|(_, decision)| matches!(decision, VerticalDecision::Airborne { .. }))
        .expect("never fell");
    assert!(fall_start > 0, "fell before reaching the lip");
    let dt = 1.0 / 60.0;
    let t_analytic = (2.0 * 3.0 / FallModel::default().g).sqrt();
    let landed_at = ys[fall_start..]
        .iter()
        .position(|&h| (-h - 3.0).abs() < 0.05)
        .expect("never landed");
    let t_landed = landed_at as f32 * dt;
    assert!(
        (t_landed - t_analytic).abs() <= dt + 1e-6,
        "landed at {t_landed:.3}s, analytic {t_analytic:.3}s"
    );
    let tail = &ys[fall_start + landed_at..];
    assert!(
        tail.windows(2).all(|w| (w[1] - w[0]).abs() < 1e-6),
        "still moving after landing"
    );
}

/// A drop just past the step band is a fall; just under it is a step-down at
/// speed — pinned live, not just on the probe rule.
#[test]
fn ledge_just_past_step_band_falls_just_under_steps() {
    let g = ledge(2.0, STEP_MAX + 0.01);
    let t = walk(
        &g,
        &ObstacleSet::default(),
        (0.5, 0.0, 0.0),
        (1.0, 0.0),
        3.0,
        60.0,
        RUN,
    );
    assert!(
        t.iter()
            .any(|(_, d)| matches!(d, VerticalDecision::Airborne { .. })),
        "drop above STEP_MAX must go airborne"
    );

    let g = ledge(2.0, STEP_MAX - 0.01);
    let t = walk(
        &g,
        &ObstacleSet::default(),
        (0.5, 0.0, 0.0),
        (1.0, 0.0),
        3.0,
        60.0,
        RUN,
    );
    assert!(
        !t.iter()
            .any(|(_, d)| matches!(d, VerticalDecision::Airborne { .. })),
        "drop below STEP_MAX must stay grounded"
    );
    let (x, _y, z) = t.last().unwrap().0;
    assert!(
        x > 4.0 && (-z + STEP_MAX - 0.01).abs() < 0.05,
        "stepped down: x={x:.2} h={:.2}",
        -z
    );
}

/// A hole wider than the footprint: fall through it and land on the lower
/// floor; a hole narrower than the footprint is bridged by the ring probes.
/// 0.8 wide > footprint diameter 0.5: falls. 0.4 wide < footprint: bridged,
/// no fall at all.
#[test]
fn wide_hole_falls_narrow_hole_bridges() {
    let g = hole(2.0, 0.8, Some(1.0));
    let t = walk(
        &g,
        &ObstacleSet::default(),
        (0.5, 0.0, 0.0),
        (1.0, 0.0),
        4.0,
        60.0,
        RUN,
    );
    assert!(
        t.iter()
            .any(|(_, d)| matches!(d, VerticalDecision::Airborne { .. })),
        "wide hole must go airborne"
    );
    let (x, _y, z) = t.last().unwrap().0;
    assert!(
        x > 3.5 && (-z + 1.0).abs() < 0.05,
        "landed on the lower floor: x={x:.2} h={:.2}",
        -z
    );

    let g = hole(2.0, 0.4, None);
    let t = walk(
        &g,
        &ObstacleSet::default(),
        (0.5, 0.0, 0.0),
        (1.0, 0.0),
        4.0,
        60.0,
        RUN,
    );
    assert!(
        !t.iter()
            .any(|(_, d)| matches!(d, VerticalDecision::Airborne { .. })),
        "narrow hole must be bridged"
    );
}

#[test]
fn shallow_trench_follows_its_floor() {
    let geometry = hole(2.0, 0.8, Some(0.3));
    let trace = walk(
        &geometry,
        &ObstacleSet::default(),
        (0.5, 0.0, 0.0),
        (1.0, 0.0),
        1.0,
        60.0,
        RUN,
    );
    assert!(trace
        .iter()
        .any(|((x, _, z), _)| (*x - 2.0).abs() < 0.2 && *z > 0.2));
    assert!(!trace
        .iter()
        .any(|(_, decision)| matches!(decision, VerticalDecision::Airborne { .. })));
    assert!(trace.last().unwrap().0 .2.abs() < 0.01);
}

/// A cliff descent is a fall, not a wall: the walker walks off and lands.
#[test]
fn cliff_descent_is_never_a_wall() {
    let g = ledge(2.0, 2.0);
    let t = walk(
        &g,
        &ObstacleSet::default(),
        (0.5, 0.0, 0.0),
        (1.0, 0.0),
        6.0,
        60.0,
        RUN,
    );
    let (x, _y, z) = t.last().unwrap().0;
    assert!(
        x > 4.0 && (-z + 2.0).abs() < 0.05,
        "walked off and landed: x={x:.2} h={:.2}",
        -z
    );
}

/// Stop / resume / settle.
///
/// Stop mid-flight: the walker settles onto the tread at speed, then resumes
/// climbing smoothly — no dip below the current tread, no zig. The walk
/// climbs ~2 treads, stops for a second on the flight, then finishes.
#[test]
fn stop_mid_flight_settles_then_resumes() {
    let g = staircase(8, 0.5, 0.3, false);
    let t = walk_with_stops(
        &g,
        &ObstacleSet::default(),
        (-2.0, 0.0, 0.0),
        &[
            (Vec2::new(1.0, 0.0), 0.6, 1.0),
            (Vec2::new(1.0, 0.0), 12.0, 0.0),
        ],
        60.0,
        RUN,
    );
    let ys = ys(&t);
    let stop_tick = (0.6 * 60.0) as usize;
    let resume_tick = stop_tick + 60;
    assert_eq!(reversals(&ys[..stop_tick]), 0, "ascent before stopping");
    assert!(
        ys[stop_tick..resume_tick]
            .windows(2)
            .all(|w| w[1] <= w[0] + 1e-4),
        "stop must settle downward"
    );
    assert_eq!(reversals(&ys[resume_tick..]), 0, "ascent after resuming");
    let (x, _y, z) = t.last().unwrap().0;
    assert!(
        (-z - 8.0 * 0.3).abs() < 0.05 && x > 8.0 * 0.5,
        "did not finish the flight: x={x:.2} h={:.2}",
        -z
    );
}

/// A 0.1 sill (dead band) snaps in one tick — no ramp, no rate-limited
/// crawl. The walk goes up to the lip and stops just past it: the first
/// grounded tick on the platform must already be at full height (poof snaps
/// instantly).
#[test]
fn sill_snaps_in_one_tick() {
    let g = parapet_platform(2.0, 0.1, 0.1);
    let t = walk(
        &g,
        &ObstacleSet::default(),
        (-2.0, 0.0, 0.0),
        (1.0, 0.0),
        4.0,
        60.0,
        RUN,
    );
    let on_platform = t
        .iter()
        .position(|&((x, _, _), _)| x > 2.3)
        .expect("never crossed");
    let (_, d) = t[on_platform];
    assert!(
        matches!(d, VerticalDecision::Poof { .. }),
        "sill must poof, got {d:?}"
    );
}

/// Landing at the top of a flight does not overshoot: y <= top + 0.01.
#[test]
fn landing_at_top_never_overshoots() {
    let g = staircase(8, 0.5, 0.3, false);
    let t = walk(
        &g,
        &ObstacleSet::default(),
        (-2.0, 0.0, 0.0),
        (1.0, 0.0),
        15.0,
        60.0,
        RUN,
    );
    let top = 8.0 * 0.3;
    assert!(
        ys(&t).iter().all(|&h| h <= top + 0.01),
        "overshot the top: {:?}",
        ys(&t)
            .iter()
            .filter(|&&h| h > top + 0.01)
            .take(4)
            .collect::<Vec<_>>()
    );
}

/// Doors / mobs.
///
/// A closed door leaf blocks the sweep like a wall... A backstop wall sits
/// far ahead: the DOOR is what must stop the walk.
#[test]
fn door_leaf_blocks() {
    let g = flat_with_wall(12.0, 3.0, NO_SUB_AREA_LINK);
    let doors = door_wall(5.0);
    let t = walk(&g, &doors, (-2.0, 0.0, 0.0), (1.0, 0.0), 8.0, 60.0, RUN);
    assert!(
        t.last().unwrap().0 .0 < 5.0 - 0.3,
        "door held: x={:.2}",
        t.last().unwrap().0 .0
    );
}

/// ...and a closed drawbridge deck is a floor: the walker crosses it without
/// falling where an open gap would drop it. The hole leaves no MZB floor over
/// x in [0, 4]; without the leaf that is a fall through the gap, with it a
/// straight crossing at floor level.
#[test]
fn door_leaf_is_a_floor() {
    let g = hole(2.0, 4.0, None);
    let t = walk(
        &g,
        &ObstacleSet::default(),
        (-3.0, 0.0, 0.0),
        (1.0, 0.0),
        6.0,
        60.0,
        RUN,
    );
    assert!(
        t.iter()
            .any(|(_, d)| matches!(d, VerticalDecision::Airborne { .. })),
        "open gap must drop the walker"
    );
    let deck = drawbridge(0.0, 4.0, 0.0);
    let t = walk(&g, &deck, (-3.0, 0.0, 0.0), (1.0, 0.0), 6.0, 60.0, RUN);
    assert!(
        !t.iter()
            .any(|(_, d)| matches!(d, VerticalDecision::Airborne { .. })),
        "deck must hold the walker up"
    );
    let (x, _y, z) = t.last().unwrap().0;
    assert!(
        x > 5.0 && (-z).abs() < 0.05,
        "crossed the deck: x={x:.2} h={:.2}",
        -z
    );
}

/// Retail's actor contact: the move is withheld for the budget, then
/// released. The backstop wall sits far ahead, so the MOB is what must
/// stop the walker: 1.5 s of travel reaches the mob with the block budget
/// still live; 6.0 s outlasts the budget, so the block expires and the
/// path crosses the mob rather than skirting it.
/// Identified binary (static read): docs/reference-citation-actors-walker-contracts.json.
#[test]
fn mob_circle_blocks_then_walks_through() {
    let g = flat_with_wall(30.0, 3.0, NO_SUB_AREA_LINK);
    let mobs = mob_circle(1, 4.0, 0.0, 0.5);
    let t = walk(&g, &mobs, (-2.0, 0.0, 0.0), (1.0, 0.0), 1.5, 60.0, RUN);
    assert!(
        t.last().unwrap().0 .0 < 4.0 - 0.85,
        "mob held: x={:.2}",
        t.last().unwrap().0 .0
    );
    let t = walk(&g, &mobs, (-2.0, 0.0, 0.0), (1.0, 0.0), 6.0, 60.0, RUN);
    let (x, y, _) = t.last().unwrap().0;
    assert!(x > 4.5, "contact budget did not expire: x={x:.2}");
    assert!(
        y.abs() < 0.05,
        "retail withholds the move; it must not deflect sideways: y={y:.2}"
    );
    assert!(
        t.iter()
            .any(|((px, py, _), _)| (px - 4.0).abs() < 0.2 && py.abs() < 0.2),
        "walked around the mob instead of through it"
    );
}

/// Standing still inside an actor's circle must not shove the player out.
/// Unverified lead (research/XIClient/src/XIClient/source/World/Actor/ControllableActor.cpp
/// ControllableActor::HandleThirdPersonControl only withholds the move). The
/// mob circle is centered a hair away: deeply overlapping at standoff.
#[test]
fn mob_circle_does_not_shove_an_idle_player() {
    let g = flat_with_wall(30.0, 3.0, NO_SUB_AREA_LINK);
    let mobs = mob_circle(1, 0.1, 0.0, 0.5);
    let t = walk(&g, &mobs, (0.0, 0.0, 0.0), (0.0, 0.0), 2.0, 60.0, RUN);
    let (x, y, _) = t.last().unwrap().0;
    assert!(
        x.abs() < 1e-3 && y.abs() < 1e-3,
        "idle player was pushed out of the overlap: ({x:.3}, {y:.3})"
    );
}

/// Drive the baseline terrain policy in key holds separated by idle gaps, at
/// the 64 Hz fixed clock. Returns the wire (x, y) after each hold and gap.
fn reference_holds(
    obstacles: &ObstacleSet,
    start: (f32, f32),
    dir: (f32, f32),
    holds: usize,
    hold_s: f32,
    gap_s: f32,
) -> Vec<(f32, f32)> {
    use super::terrain_policy::{step as policy_step, TerrainPolicy};
    const HZ: f32 = 64.0;
    let g = flat_floor();
    let dt = 1.0 / HZ;
    let mut state = Walker::default();
    let (mut x, mut y, mut z) = (start.0, start.1, 0.0);
    let mut trace = Vec::new();
    for _ in 0..holds {
        for (seconds, speed) in [(hold_s, RUN), (gap_s, 0.0)] {
            for _ in 0..(seconds * HZ).round() as usize {
                let res = policy_step(
                    TerrainPolicy::Reference,
                    &g,
                    obstacles,
                    &mut state,
                    x,
                    y,
                    z,
                    dir.0 * speed * dt,
                    dir.1 * speed * dt,
                    RUN,
                    dt,
                    false,
                    true,
                );
                x += res.dx;
                y += res.dy;
                z = res.feet_z;
            }
        }
        trace.push((x, y));
    }
    trace
}

/// The reference stops at a town NPC and an idle monster and holds there for
/// every further 300 ms key hold (kuluu-next-qsxo paired trials). Each idle gap
/// stands clear of the contact radius, so the next hold starts a new budget.
/// A per-tick test let a terrain frame carry the walker into the radius, where
/// the idle test spent the budget and the next hold walked through.
#[test]
fn reference_policy_holds_at_an_actor_across_key_holds() {
    const CENTER: f32 = 4.0;
    const RADIUS: f32 = 0.5;
    let reach = super::consts::BODY_RADIUS + RADIUS;
    let mobs = mob_circle(1, CENTER, 0.0, RADIUS);
    let head_on = reference_holds(&mobs, (0.0, 0.0), (1.0, 0.0), 8, 0.3, 0.4);
    let stop = head_on[2].0;
    assert!(
        stop < CENTER - reach + 1e-3 && stop > CENTER - reach - 0.25,
        "stops at the contact radius: {head_on:?}"
    );
    for &(x, y) in &head_on[2..] {
        assert!(
            (x - stop).abs() < 1e-4 && y.abs() < 1e-4,
            "stays stopped: {head_on:?}"
        );
    }

    // 30 degrees off the line through the centre: the path still meets the
    // circle, and the move is withheld rather than deflected round it.
    let (s, c) = 30f32.to_radians().sin_cos();
    let start = (CENTER - 3.0 * c, -3.0 * s);
    let angled = reference_holds(&mobs, start, (c, s), 8, 0.3, 0.4);
    let last = *angled.last().unwrap();
    let gap = Vec2::new(last.0 - CENTER, -last.1).length() - reach;
    assert!(
        (-1e-3..0.25).contains(&gap),
        "angled approach stops at the radius: {angled:?}"
    );
    assert!(
        angled[angled.len() - 4..]
            .iter()
            .all(|p| (p.0 - last.0).abs() < 1e-4 && (p.1 - last.1).abs() < 1e-4),
        "angled approach stays stopped: {angled:?}"
    );
}

/// One sustained hold spends the reference's 30-tick budget (0.5 s) and then
/// walks through the actor; the move is never deflected sideways.
#[test]
fn reference_policy_walks_through_after_a_sustained_hold() {
    let mobs = mob_circle(1, 4.0, 0.0, 0.5);
    let trace = reference_holds(&mobs, (0.0, 0.0), (1.0, 0.0), 1, 3.0, 0.0);
    let (x, y) = trace[0];
    assert!(x > 5.0 && y.abs() < 1e-4, "budget expired: ({x}, {y})");
}

/// An actor kind the policy leaves out of the obstacle set does not stop the
/// walker.
#[test]
fn reference_policy_passes_an_empty_actor_set() {
    let trace = reference_holds(&ObstacleSet::default(), (0.0, 0.0), (1.0, 0.0), 8, 0.3, 0.4);
    assert!(trace.last().unwrap().0 > 8.0, "{trace:?}");
}

/// Diagonals / strafes.
///
/// Diagonal ascent at 30/45/60 degrees to the flight: the plane fit carries
/// it. The wire direction is +x with a -y component (bevy +z); the full
/// diagonal stays on the fixture so the stair motion is measurable.
#[test]
fn diagonal_ascent() {
    for deg in [30.0f32, 45.0, 60.0] {
        let a = deg.to_radians();
        let dir = (a.cos(), -a.sin());
        let g = staircase_width(10, 0.5, 0.3, false, TEST_FLOOR_EXTENT);
        let t = walk(
            &g,
            &ObstacleSet::default(),
            (-2.0, 4.0, 0.0),
            dir,
            20.0,
            60.0,
            RUN,
        );
        let z = t.last().unwrap().0 .2;
        let ys = ys(&t);
        assert_eq!(reversals(&ys), 0, "zig on diagonal {deg}");
        assert!(-z > 1.5, "barely climbed at {deg}: h={:.2}", -z);
    }
}

/// Strafe along a tread edge: the lateral gradient keeps the target
/// continuous. The walk goes +x hugging the flight's near side (z = -2.6 in
/// bevy = wire y +2.6).
#[test]
fn strafe_along_tread_edge() {
    let g = staircase(8, 0.5, 0.3, false);
    let t = walk(
        &g,
        &ObstacleSet::default(),
        (-2.0, 2.6, 0.0),
        (1.0, 0.0),
        15.0,
        60.0,
        RUN,
    );
    let ys = ys(&t);
    assert_eq!(reversals(&ys), 0, "strafe zig: {ys:?}");
    let (x, _y, z) = t.last().unwrap().0;
    assert!(
        (-z - 8.0 * 0.3).abs() < 0.05 && x > 8.0 * 0.5,
        "strafed up the flight: x={x:.2} h={:.2}",
        -z
    );
}

/// Horizontal outcomes: the panel's "why am I stopped".
///
/// Flat test floor.
fn flat_floor() -> MzbCollisionGeometry {
    let mut b = MzbCollisionBlock::default();
    quad(
        &mut b,
        [
            Vec3::new(-TEST_FLOOR_EXTENT, 0.0, -TEST_FLOOR_EXTENT),
            Vec3::new(TEST_FLOOR_EXTENT, 0.0, -TEST_FLOOR_EXTENT),
            Vec3::new(TEST_FLOOR_EXTENT, 0.0, TEST_FLOOR_EXTENT),
            Vec3::new(-TEST_FLOOR_EXTENT, 0.0, TEST_FLOOR_EXTENT),
        ],
        Vec3::Y,
        NO_SUB_AREA_LINK,
    );
    MzbCollisionGeometry::from_block(b)
}

/// Two quads meeting in an inside corner at the origin: the interior is
/// x < 0, z < 0 (bevy), so the faces point +x / +z into it.
fn inside_corner() -> MzbCollisionGeometry {
    let mut b = MzbCollisionBlock::default();
    quad(
        &mut b,
        [
            Vec3::new(0.0, 0.0, -10.0),
            Vec3::new(0.0, 0.0, 10.0),
            Vec3::new(0.0, 3.0, 10.0),
            Vec3::new(0.0, 3.0, -10.0),
        ],
        Vec3::new(1.0, 0.0, 0.0),
        NO_SUB_AREA_LINK,
    );
    quad(
        &mut b,
        [
            Vec3::new(-10.0, 0.0, 0.0),
            Vec3::new(10.0, 0.0, 0.0),
            Vec3::new(10.0, 3.0, 0.0),
            Vec3::new(-10.0, 3.0, 0.0),
        ],
        Vec3::new(0.0, 0.0, 1.0),
        NO_SUB_AREA_LINK,
    );
    MzbCollisionGeometry::from_block(b)
}

/// One fixed tick of [`step`], wire boundary like dispatch.
fn tick(
    geom: &MzbCollisionGeometry,
    obstacles: &ObstacleSet,
    state: &mut Walker,
    x: f32,
    y: f32,
    z: f32,
    dx: f32,
    dy: f32,
    noclip: bool,
) -> super::StepResult {
    let dt = 1.0 / 60.0;
    step(
        geom, obstacles, state, x, y, z, dx, dy, RUN, dt, noclip, true,
    )
}

/// Open ground: every tick honors the full input (Moved). The idle tick
/// carries no input (NoInput). Noclip bypasses the sweep and the contact
/// check.
#[test]
fn horizontal_outcome_moved_no_input_noclip() {
    let g = flat_floor();
    let obstacles = ObstacleSet::default();
    let mut state = Walker::default();
    let dt = 1.0 / 60.0;
    let mut x = 0.0f32;
    for _ in 0..30 {
        let res = tick(
            &g,
            &obstacles,
            &mut state,
            x,
            0.0,
            0.0,
            RUN * dt,
            0.0,
            false,
        );
        assert!(
            matches!(res.outcome, HorizontalOutcome::Moved),
            "open ground must be Moved, got {:?}",
            res.outcome
        );
        x += res.dx;
    }
    let res = tick(&g, &obstacles, &mut state, x, 0.0, 0.0, 0.0, 0.0, false);
    assert!(
        matches!(res.outcome, HorizontalOutcome::NoInput),
        "idle tick must be NoInput, got {:?}",
        res.outcome
    );
    let res = tick(&g, &obstacles, &mut state, x, 0.0, 0.0, RUN * dt, 0.0, true);
    assert!(
        matches!(res.outcome, HorizontalOutcome::Noclip),
        "noclip must be Noclip, got {:?}",
        res.outcome
    );
}

/// Approach the wall, then keep pushing head-on at standoff. The bisection
/// leaves the body a hair off the face, so the tick creeps by a sliver; it
/// must not be a real advance.
#[test]
fn horizontal_outcome_wall_hold_at_flat_wall() {
    let g = flat_with_wall(2.0, 3.0, NO_SUB_AREA_LINK);
    let obstacles = ObstacleSet::default();
    let mut state = Walker::default();
    let dt = 1.0 / 60.0;
    let mut x = -2.0f32;
    for _ in 0..60 {
        let res = tick(
            &g,
            &obstacles,
            &mut state,
            x,
            0.0,
            0.0,
            RUN * dt,
            0.0,
            false,
        );
        x += res.dx;
    }
    let res = tick(
        &g,
        &obstacles,
        &mut state,
        x,
        0.0,
        0.0,
        RUN * dt,
        0.0,
        false,
    );
    match res.outcome {
        HorizontalOutcome::WallHold { contact } => {
            assert!(contact.is_some(), "wall hold must carry the contact");
            assert!(
                res.dx.abs() < RUN * dt / 100.0,
                "held: dx={:.6} (input {:.4})",
                res.dx,
                RUN * dt
            );
        }
        other => panic!("head-on standoff must be WallHold, got {other:?}"),
    }
}

/// Walk diagonally into the corner's point from the open quadrant: the slide
/// along the first wall dead-ends on the second, so the body stops at the
/// corner's standoff. The tick displacement must not exceed the input. The
/// body ends at the corner's standoff, well short of the start: it advanced
/// toward the point and then held.
#[test]
fn horizontal_outcome_wall_hold_at_inside_corner() {
    let g = inside_corner();
    let obstacles = ObstacleSet::default();
    let mut state = Walker::default();
    let dt = 1.0 / 60.0;
    let m = RUN * dt / 2.0f32.sqrt();
    let mut x = 2.0f32;
    let mut y = -2.0f32;
    for _ in 0..60 {
        let res = tick(&g, &obstacles, &mut state, x, y, 0.0, -m, m, false);
        x += res.dx;
        y += res.dy;
        assert!(
            res.dx.abs() <= m + 1e-6 && res.dy.abs() <= m + 1e-6,
            "overshot the tick's input: ({:.4}, {:.4})",
            res.dx,
            res.dy
        );
    }
    assert!(
        (0.2..0.8).contains(&x) && (-0.8..-0.2).contains(&y),
        "corner: body at wire ({x:.3}, {y:.3})"
    );
    let res = tick(&g, &obstacles, &mut state, x, y, 0.0, -m, m, false);
    match res.outcome {
        HorizontalOutcome::WallHold { contact } => {
            assert!(contact.is_some(), "corner hold must carry the contact");
        }
        other => panic!("inside corner must be WallHold, got {other:?}"),
    }
}

/// The 30 degree wall from `oblique_wall_slide_keeps_full_speed`. Sliding
/// along a wall 30 degrees off the input keeps cos(30) ~ 0.87 of it; the
/// ratio must sit in the slide band, not read as a full move or a stop.
#[test]
fn horizontal_outcome_slid_along_oblique_wall() {
    let mut b = MzbCollisionBlock::default();
    quad(
        &mut b,
        [
            Vec3::new(-TEST_FLOOR_EXTENT, 0.0, -TEST_FLOOR_EXTENT),
            Vec3::new(TEST_FLOOR_EXTENT, 0.0, -TEST_FLOOR_EXTENT),
            Vec3::new(TEST_FLOOR_EXTENT, 0.0, TEST_FLOOR_EXTENT),
            Vec3::new(-TEST_FLOOR_EXTENT, 0.0, TEST_FLOOR_EXTENT),
        ],
        Vec3::Y,
        NO_SUB_AREA_LINK,
    );
    let a = Vec3::new(4.0, 0.0, -6.0);
    let c = Vec3::new(4.0 + 12.0 / 30_f32.to_radians().tan(), 0.0, 6.0);
    quad(
        &mut b,
        [a, c, c + Vec3::Y * 3.0, a + Vec3::Y * 3.0],
        (c - a).cross(Vec3::Y).normalize(),
        NO_SUB_AREA_LINK,
    );
    let g = MzbCollisionGeometry::from_block(b);
    let obstacles = ObstacleSet::default();
    let mut state = Walker::default();
    let dt = 1.0 / 60.0;
    let mut x = -4.0f32;
    let mut y = 0.0f32;
    let mut slid: Option<f32> = None;
    for _ in 0..300 {
        let res = tick(&g, &obstacles, &mut state, x, y, 0.0, RUN * dt, 0.0, false);
        x += res.dx;
        y += res.dy;
        if let HorizontalOutcome::Slid { ratio } = res.outcome {
            slid = Some(ratio);
        }
    }
    let ratio = slid.expect("never slid along the oblique wall");
    assert!(
        (0.7..0.95).contains(&ratio),
        "slide ratio {ratio:.3} is not the 30 degree projection"
    );
}

/// One tick into the mob's circle: the move is withheld, not deflected. The
/// projected body (one tick ahead) must sit inside the circle: the standoff
/// gap must stay under the 0.9 combined radii or nothing blocks.
#[test]
fn horizontal_outcome_actor_contact_carries_the_mob() {
    let g = flat_with_wall(30.0, 3.0, NO_SUB_AREA_LINK);
    let mobs = mob_circle(7, 0.8, 0.0, 0.5);
    let mut state = Walker::default();
    let dt = 1.0 / 60.0;
    let res = tick(&g, &mobs, &mut state, 0.0, 0.0, 0.0, RUN * dt, 0.0, false);
    match res.outcome {
        HorizontalOutcome::ActorContact { mob, contact } => {
            assert_eq!(mob, 7, "must name the blocking actor");
            assert!(contact.is_some(), "actor contact must carry the point");
            assert!(res.dx.abs() < 1e-6, "withheld: dx={:.6}", res.dx);
        }
        other => panic!("mob overlap must be ActorContact, got {other:?}"),
    }
}

/// The plaza curb near Ailbeche rises from -0.5 to 0.0 in Bevy space.
/// The former 0.4-yalm limit stopped ascent at wire y=24.264 forever.
#[test]
fn north_san_doria_plaza_curb() {
    use kuluu_render::dat_mzb::{build_collision_geometry, load_mzb_placed};
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        return;
    };
    bevy::tasks::AsyncComputeTaskPool::get_or_init(bevy::tasks::TaskPool::new);
    let file = ffxi_dat::zone_dat::effective_zone_dat_file_id(Some(231), None).unwrap();
    let (meshes, instances) = load_mzb_placed(&root, file, None).unwrap();
    let geom =
        MzbCollisionGeometry::from_block(build_collision_geometry(&meshes, &instances, Some(file)));
    let lower = geom.ground_nearest(Vec2::new(0.0, -27.0), -0.5).unwrap();
    let upper = geom.ground_nearest(Vec2::new(0.0, -21.0), 0.0).unwrap();
    assert!((upper - lower - 0.5).abs() < 0.001);
    for hz in [30.0, 60.0, 120.0] {
        for dir in [(0.0, -1.0), (0.6, -0.8), (-0.6, -0.8)] {
            let trace = walk(
                &geom,
                &ObstacleSet::default(),
                (0.0, 27.0, -lower),
                dir,
                1.5,
                hz,
                RUN,
            );
            let (x, y, z) = trace.last().unwrap().0;
            assert!(
                y < 23.0 && (z + upper).abs() < 0.001,
                "curb ascent failed at {hz} Hz, dir={dir:?}: ({x}, {y}, {z})"
            );
            assert!(
                trace
                    .iter()
                    .all(|(_, decision)| !matches!(decision, VerticalDecision::Airborne { .. })),
                "curb ascent lost support at {hz} Hz"
            );
            let back = walk(
                &geom,
                &ObstacleSet::default(),
                (x, y, z),
                (-dir.0, -dir.1),
                1.5,
                hz,
                RUN,
            );
            let (_, return_y, return_z) = back.last().unwrap().0;
            assert!(
                return_y > 26.0 && (return_z + lower).abs() < 0.001,
                "curb descent failed at {hz} Hz: {return_y}, {return_z}"
            );
        }
    }
}

/// Loads the placed collision geometry of a zone from the test install.
pub(crate) fn zone_collision(root: &ffxi_dat::archive::DatRoot, zone: u16) -> MzbCollisionGeometry {
    use kuluu_render::dat_mzb::{build_collision_geometry, load_mzb_placed};
    bevy::tasks::AsyncComputeTaskPool::get_or_init(bevy::tasks::TaskPool::new);
    let file = ffxi_dat::zone_dat::effective_zone_dat_file_id(Some(zone), None).unwrap();
    let (meshes, instances) = load_mzb_placed(root, file, None).unwrap();
    MzbCollisionGeometry::from_block(build_collision_geometry(&meshes, &instances, Some(file)))
}

/// Runs the reference policy at 60 Hz for `ticks` ticks of one wire direction at `speed`.
fn reference_ticks(
    geom: &MzbCollisionGeometry,
    state: &mut Walker,
    at: &mut (f32, f32, f32),
    dir: (f32, f32),
    speed: f32,
    ticks: usize,
) -> Vec<((f32, f32, f32), VerticalDecision)> {
    use super::terrain_policy::{step as policy_step, TerrainPolicy};
    let dt = 1.0 / 60.0;
    (0..ticks)
        .map(|_| {
            let res = policy_step(
                TerrainPolicy::Reference,
                geom,
                &ObstacleSet::default(),
                state,
                at.0,
                at.1,
                at.2,
                dir.0 * speed * dt,
                dir.1 * speed * dt,
                RUN,
                dt,
                false,
                true,
            );
            *at = (at.0 + res.dx, at.1 + res.dy, res.feet_z);
            (*at, res.decision)
        })
        .collect()
}

/// Bastok Mines wall slide from reference observation stair-obs-0cy17 (pin 4cb22de, 30 Hz frames).
///
/// Wall object 1091 is one-sided and faces +y. The reference actor stood behind its lower face at
/// height 3.0 and walked toward +y through it. One frame later it stood in front at
/// (-9.9457, -30.6236). It then slid along +x at y -30.5 to -30.65 and height 3.0 on every frame.
/// The bob reported in kuluu-next-0cy.17 started on the 4.015 sill above that face. The reference
/// trace never reached that state, so this test pins the observed path instead.
#[test]
fn bastok_mines_wall_slide_holds_reference_height() {
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        return;
    };
    let geom = zone_collision(&root, 234);
    let mut state = Walker::default();
    let mut at = (-9.7956, -31.2023, -3.0);
    // One 30 Hz terrain frame toward the face's back, as reference frames 22 to 23.
    reference_ticks(&geom, &mut state, &mut at, (-0.883, 0.469), RUN, 2);
    assert!(
        (at.0 + 9.9457).abs() < 0.01 && (at.1 + 30.6236).abs() < 0.01 && (at.2 + 3.0).abs() < 0.001,
        "push-out through the wall's back missed the reference point: {at:?}"
    );
    let start_x = at.0;
    let trace = reference_ticks(&geom, &mut state, &mut at, (0.89, -0.46), RUN, 180);
    for (tick, ((x, y, z), decision)) in trace.iter().enumerate() {
        assert!(
            (z + 3.0).abs() <= 0.02 && !matches!(decision, VerticalDecision::Airborne { .. }),
            "tick {tick} left the 3.0 floor at ({x}, {y}): height {}, {decision:?}",
            -z
        );
        assert!(
            (-30.7..=-30.4).contains(y),
            "tick {tick} left the wall face: y {y}"
        );
    }
    assert!(at.0 - start_x > 10.0, "slide stalled along +x: {at:?}");
}

/// North San d'Oria platform edge from the same observation record.
///
/// Platform object 464 is a 2.0 floor under the requested start, next to a lip and a pillar. On its
/// first moving frame the reference actor rose to 2.1992 at (32.4349, 6.3597), past the platform
/// edge, and then fell to the 0.30 floor. Kuluu's first query gives the same point. So that fall
/// does not show that the reference lacks the 2.0 floor.
#[test]
fn north_san_doria_platform_first_query_matches_reference_push() {
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        return;
    };
    let geom = zone_collision(&root, 231);
    let ground = geom.ground_nearest(Vec2::new(31.8, -6.4), 2.0).unwrap();
    assert!(
        (ground - 2.0).abs() < 0.001,
        "platform floor missing: {ground}"
    );
    let mut state = Walker::default();
    let mut at = (31.8, 6.4, -2.0);
    reference_ticks(&geom, &mut state, &mut at, (0.0, 0.0), 0.0, 2);
    assert!(
        (at.0 - 32.4349).abs() < 0.002
            && (at.1 - 6.3597).abs() < 0.002
            && (at.2 + 2.1992).abs() < 0.002,
        "first query push differs from the reference: {at:?}"
    );
}

/// Bastok Mines seed at true height 4.0153 over the deferred 4.024 floor, idle (kuluu-next-0cy.17).
/// The reference is pushed to (-9.8, -30.71) at height 3.93 on the first frames and holds there.
#[test]
fn bastok_mines_idle_seed_settles_on_the_sill_without_oscillation() {
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        return;
    };
    let geom = zone_collision(&root, 234);
    let mut state = Walker::default();
    let mut at = (-9.8, -31.2, -4.0153);
    let trace = reference_ticks(&geom, &mut state, &mut at, (0.0, 0.0), 0.0, 240);
    assert!(
        (at.1 + 30.71).abs() < 0.03 && (-at.2 - 3.93).abs() < 0.03,
        "idle seed did not settle on the 3.93 sill at y -30.71: {at:?}"
    );
    for window in trace[trace.len() - 120..].windows(2) {
        let (a, b) = (window[0].0, window[1].0);
        assert!(
            (a.0 - b.0).abs() < 1e-3 && (a.1 - b.1).abs() < 1e-3 && (a.2 - b.2).abs() < 1e-3,
            "settled idle walker moves: {a:?} -> {b:?}"
        );
    }
}

/// North San d'Oria seed at true height 2.0 on the platform, idle. The first frame matches the
/// reference push to (32.4349, 6.3597) at 2.1992.
#[test]
fn north_san_doria_idle_platform_seed_is_pushed_off_the_platform() {
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        return;
    };
    let geom = zone_collision(&root, 231);
    let mut state = Walker::default();
    let mut at = (31.8, 6.4, -2.0);
    let trace = reference_ticks(&geom, &mut state, &mut at, (0.0, 0.0), 0.0, 4);
    let ((x, y, z), _) = trace[1];
    assert!(
        (x - 32.4349).abs() < 0.002 && (y - 6.3597).abs() < 0.002 && (z + 2.1992).abs() < 0.002,
        "first frame differs from the reference push: {:?}",
        trace[1]
    );
}

/// The reference rows after a dt 4 zone-in stall: 2.1992, 1.8716, then (32.6559, 6.5807) at 1.4206,
/// held 1.4206, 0.0 and the 0.3008 lip. Only the 0.0 floor lies in that column.
/// The first call is a 0.2 s stall, which runs one update with an elevated frame delta. The fall
/// then reaches 1.8716, where the wall push moves the actor off the platform edge. The 2.0
/// platform stays under the march but must not report support once the push took the actor away.
#[test]
fn north_san_doria_idle_platform_seed_falls_to_the_lower_floor() {
    use super::terrain_policy::{step as policy_step, TerrainPolicy};
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        return;
    };
    let geom = zone_collision(&root, 231);
    let mut state = Walker::default();
    let mut at = (31.8, 6.4, -2.0);
    let mut trace = vec![];
    for tick in 0..60 {
        let dt = if tick == 0 { 0.2 } else { 1.0 / 30.0 };
        let res = policy_step(
            TerrainPolicy::Reference,
            &geom,
            &ObstacleSet::default(),
            &mut state,
            at.0,
            at.1,
            at.2,
            0.0,
            0.0,
            RUN,
            dt,
            false,
            true,
        );
        at = (at.0 + res.dx, at.1 + res.dy, res.feet_z);
        trace.push(at);
    }
    let close = |got: (f32, f32, f32), x: f32, y: f32, h: f32| {
        (got.0 - x).abs() < 0.002 && (got.1 - y).abs() < 0.002 && (-got.2 - h).abs() < 0.002
    };
    assert!(close(trace[0], 32.4349, 6.3597, 2.1992), "{:?}", trace[0]);
    assert!(close(trace[1], 32.4349, 6.3597, 1.8716), "{:?}", trace[1]);
    assert!(close(trace[2], 32.6559, 6.5807, 1.4206), "{:?}", trace[2]);
    // The pushed actor then holds 1.4206 for the rest of the dt 4 hold, reads 0.0 at the hold
    // end, and lands on the lip with no fall step in between.
    assert!(close(trace[3], 32.6559, 6.5807, 1.4206), "{:?}", trace[3]);
    assert!(close(trace[4], 32.6559, 6.5807, 0.0), "{:?}", trace[4]);
    assert!(close(trace[5], 32.6559, 6.5807, 0.3008), "{:?}", trace[5]);
    assert!(close(trace[6], 32.6559, 6.5807, 0.3008), "{:?}", trace[6]);
    let last = -trace.last().unwrap().2;
    assert!(
        (last - 0.3008).abs() < 0.02,
        "did not settle on the 0.3008 lip: {last}"
    );
}

/// Reference rows after a dt 11 placement stall (a 0.72 s stall): 2.1992, then the push to
/// (32.6559, 6.5807) at 1.4482 on the second update, held through the rest of the hold, 0.0 at its
/// end, and the 0.3008 lip.
#[test]
fn north_san_doria_platform_long_stall_holds_the_pushed_height() {
    use super::terrain_policy::{step as policy_step, TerrainPolicy};
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        return;
    };
    let geom = zone_collision(&root, 231);
    let mut state = Walker::default();
    let mut at = (31.8, 6.4, -2.0);
    let mut rows = vec![];
    for tick in 0..8 {
        let dt = if tick == 0 { 0.72 } else { 1.0 / 30.0 };
        let res = policy_step(
            TerrainPolicy::Reference,
            &geom,
            &ObstacleSet::default(),
            &mut state,
            at.0,
            at.1,
            at.2,
            0.0,
            0.0,
            RUN,
            dt,
            false,
            true,
        );
        at = (at.0 + res.dx, at.1 + res.dy, res.feet_z);
        rows.push((at.0, at.1, -at.2));
    }
    let want = [
        (32.4349, 6.3597, 2.1992),
        (32.6559, 6.5807, 1.4482),
        (32.6559, 6.5807, 1.4482),
        (32.6559, 6.5807, 1.4482),
        (32.6559, 6.5807, 0.0),
        (32.6559, 6.5807, 0.3008),
        (32.6559, 6.5807, 0.3008),
    ];
    for (got, want) in rows.iter().zip(want) {
        assert!(
            (got.0 - want.0).abs() < 0.002
                && (got.1 - want.1).abs() < 0.002
                && (got.2 - want.2).abs() < 0.002,
            "{rows:?}"
        );
    }
}

/// Recorded placement rows on the zone 231 platform (research capture of three reference runs): a
/// stall of about 0.144 s is one update, then 30 Hz. Published heights are 2.1992, 1.9532, 2.0,
/// 2.0, then about 0.0 with x and y unchanged, then the actor is pushed to (32.6559, 6.5807) and
/// falls 1.3183, 1.154, 0.908, 0.5803 to the 0.3008 lip. The 0.0 row is the placement ground
/// probe: only the 0.0 floor lies under the pushed centre, and the next query runs from the
/// stored 2.0 height to it.
#[test]
fn north_san_doria_platform_placement_stall_replays_the_trial_rows() {
    use super::terrain_policy::{step as policy_step, TerrainPolicy};
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        return;
    };
    let geom = zone_collision(&root, 231);
    let mut state = Walker::default();
    let mut at = (31.8, 6.4, -2.0);
    let mut rows = vec![];
    for tick in 0..12 {
        let dt = if tick == 0 { 0.144 } else { 1.0 / 30.0 };
        let res = policy_step(
            TerrainPolicy::Reference,
            &geom,
            &ObstacleSet::default(),
            &mut state,
            at.0,
            at.1,
            at.2,
            0.0,
            0.0,
            RUN,
            dt,
            false,
            true,
        );
        at = (at.0 + res.dx, at.1 + res.dy, res.feet_z);
        rows.push((at.0, at.1, -at.2));
    }
    let want = [
        (32.4349, 6.3597, 2.1992),
        (32.4349, 6.3597, 1.9532),
        (32.4349, 6.3597, 2.0),
        (32.4349, 6.3597, 2.0),
        (32.4349, 6.3597, 0.0),
        (32.6559, 6.5807, 1.3183),
        (32.6559, 6.5807, 1.154),
        (32.6559, 6.5807, 0.908),
        (32.6559, 6.5807, 0.5803),
        (32.6559, 6.5807, 0.3008),
    ];
    for (got, want) in rows.iter().zip(want) {
        assert!(
            (got.0 - want.0).abs() < 0.002
                && (got.1 - want.1).abs() < 0.002
                && (got.2 - want.2).abs() < 0.002,
            "{rows:?}"
        );
    }
    for got in &rows[10..] {
        assert!((got.2 - 0.3008).abs() < 0.002, "{rows:?}");
    }
}

/// `!pos -494.02 -0.34 136.41` in zone 288. The point is behind a steep rock wall and its column has
/// no floor, so the placement takes the wall 7.0 above zero. The reference rests on the floor at the
/// foot of the wall, 0.1 above zero. Every frame at 15 FPS is longer than the hitch limit.
#[test]
fn escha_zitah_cleft_placement_slides_to_the_floor_at_any_frame_rate() {
    use super::terrain_policy::{step as policy_step, TerrainPolicy};
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        return;
    };
    let geom = zone_collision(&root, 288);
    let sent = (-494.02, 136.41, -0.34);
    let floor_z = geom.ground_seed_wire_z(sent.0, sent.1, sent.2).unwrap();
    let arrival = Vec3::new(sent.0, -sent.2, -sent.1);
    let settled = super::reference_contact::settle_placement(&geom, arrival, -floor_z);
    let (slow, steady) = (1.0 / 15.0, 1.0 / 30.0);
    for (first, dt) in [(slow, slow), (0.72, slow), (steady, steady), (0.72, steady)] {
        let mut state = Walker::default();
        let mut at = (settled.x, -settled.z, floor_z);
        for tick in 0..120 {
            let res = policy_step(
                TerrainPolicy::Reference,
                &geom,
                &ObstacleSet::default(),
                &mut state,
                at.0,
                at.1,
                at.2,
                0.0,
                0.0,
                RUN,
                if tick == 0 { first } else { dt },
                false,
                true,
            );
            at = (at.0 + res.dx, at.1 + res.dy, res.feet_z);
        }
        assert!((at.2 + 0.1).abs() < 0.05, "{first} then {dt}: {at:?}");
    }
}

/// Walks +x into the void edges of zone 230 at (7.5, -110.5) (void from x 7.0, floor 1.4 below
/// zero) and (31.5, -91.5) (void from 31.0, floor 2.2 below zero). The reference advances 0.17 per
/// 30 Hz frame, then alternates two positions every frame with constant height:
/// 6.6622/6.8322 and 30.9958/31.1658. Kuluu alternates every second 60 Hz tick, which is the
/// same terrain frame cadence, within 0.01 of those positions.
#[test]
fn south_san_doria_void_edges_hold_a_two_frame_limit_cycle() {
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        return;
    };
    let geom = zone_collision(&root, 230);
    for (void_x, y0, floor_h, cycle) in [
        (7.0f32, -110.5f32, -1.4f32, (6.6622f32, 6.8322f32)),
        (31.0, -91.5, -2.2, (30.9958, 31.1658)),
    ] {
        let mut state = Walker::default();
        let mut at = (void_x - 2.5, y0, -floor_h);
        let trace = reference_ticks(&geom, &mut state, &mut at, (1.0, 0.0), RUN, 150);
        let tail = &trace[trace.len() - 40..];
        let (mut low, mut high) = (false, false);
        for ((x, _, z), _) in tail {
            low |= (x - cycle.0).abs() < 0.01;
            high |= (x - cycle.1).abs() < 0.01;
            assert!(
                (x - cycle.0).abs() < 0.01 || (x - cycle.1).abs() < 0.01,
                "void {void_x}: x {x} is off the reference cycle {cycle:?}"
            );
            assert!(
                (-z - floor_h).abs() < 0.07,
                "void {void_x}: height {} left the floor {floor_h}",
                -z
            );
        }
        assert!(low && high, "void {void_x}: no alternation in {tail:?}");
    }
}

/// Port San d'Oria head-on wall push from reference trace ref-rel2.
///
/// Holding forward at rotation 0 from (17.12, -142) at 0.170 per 30 Hz frame, the reference body
/// alternates 19.340 and 19.510 on every frame and its lateral coordinate stays at -142.
/// On a steady cadence the walker repeats that cycle. A frame hitch runs one long update,
/// which this test does not cover.
#[test]
fn port_san_doria_head_on_push_alternates_without_lateral_drift() {
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        return;
    };
    let geom = zone_collision(&root, 232);
    let mut state = Walker::default();
    let mut at = (17.12, -142.0, -8.0);
    let trace = reference_ticks(&geom, &mut state, &mut at, (1.0, 0.0), 5.1, 200);
    for (tick, ((x, y, _), _)) in trace.iter().enumerate() {
        assert_eq!(*y, -142.0, "tick {tick} drifted sideways at x {x}");
    }
    let frames: Vec<f32> = trace
        .iter()
        .skip(80)
        .step_by(2)
        .map(|((x, _, _), _)| *x)
        .collect();
    for pair in frames.chunks(2) {
        let (lo, hi) = (pair[0].min(pair[1]), pair[0].max(pair[1]));
        assert!(
            (lo - 19.340).abs() < 0.002 && (hi - 19.510).abs() < 0.002,
            "the push left the 19.340/19.510 cycle: {pair:?}"
        );
    }
}

/// San d'Oria Mog House corner at wire (0, 0, 0), heading 165, holding forward for 5 s.
///
/// The reference updates terrain at its measured 34 or 35 ms frame interval, so its held positions
/// rarely repeat. A constant 1/30 s step repeats near a period-8 cycle. This measures the share of
/// held positions that lie within 2 mm of an earlier held position, from the 61st moving frame.
#[test]
fn mog_house_corner_held_positions_do_not_repeat_under_measured_intervals() {
    use super::reference_motion::FrameClock;
    use super::terrain_policy::{step as policy_step, TerrainPolicy};
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        return;
    };
    use kuluu_render::dat_mzb::{build_collision_geometry, load_mzb_placed};
    bevy::tasks::AsyncComputeTaskPool::get_or_init(bevy::tasks::TaskPool::new);
    let file = ffxi_dat::zone_dat::effective_zone_dat_file_id(Some(230), Some(289)).unwrap();
    let (meshes, instances) = load_mzb_placed(&root, file, None).unwrap();
    let geom =
        MzbCollisionGeometry::from_block(build_collision_geometry(&meshes, &instances, Some(file)));
    let angle = 164.0_f32 * std::f32::consts::TAU / 256.0;
    let dir = (angle.cos(), -angle.sin());
    let tick = 1.0 / 60.0;
    let step = |state: &mut Walker, at: &mut (f32, f32, f32)| {
        let res = policy_step(
            TerrainPolicy::Reference,
            &geom,
            &ObstacleSet::default(),
            state,
            at.0,
            at.1,
            at.2,
            dir.0 * RUN * tick,
            dir.1 * RUN * tick,
            RUN,
            tick,
            false,
            true,
        );
        *at = (at.0 + res.dx, at.1 + res.dy, res.feet_z);
    };
    let held_share = |positions: &[(f32, f32)]| -> f32 {
        let held = &positions[60.min(positions.len())..];
        let repeats = held
            .iter()
            .enumerate()
            .skip(1)
            .filter(|(i, p)| {
                held[..*i]
                    .iter()
                    .any(|q| (q.0 - p.0).hypot(q.1 - p.1) <= 0.002)
            })
            .count();
        repeats as f32 / (held.len().max(2) - 1) as f32
    };
    // Constant 1/30 s step: two 60 Hz ticks per terrain update.
    let mut state = Walker::default();
    let mut at = (0.0_f32, 0.0_f32, 0.0_f32);
    let mut constant = vec![];
    for _ in 0..300 {
        step(&mut state, &mut at);
        if state.reference.advanced {
            constant.push((at.0, at.1));
        }
    }
    // Measured 34 or 35 ms frames, one update each, in the reference's 65:35 mix.
    let mut state = Walker::default();
    let mut at = (0.0_f32, 0.0_f32, 0.0_f32);
    let mut seed = 0x2545_f491_4f6c_dd1d_u64;
    let mut key = 0_u128;
    let mut measured = vec![];
    for _ in 0..150 {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let delta = if (seed >> 33) < (1_u64 << 31) * 35 / 100 {
            0.035
        } else {
            0.034
        };
        state.reference.note_frame(Some(FrameClock {
            key,
            delta,
            step: tick as f64,
        }));
        key += (delta * 1e9).round() as u128;
        step(&mut state, &mut at);
        if state.reference.advanced {
            measured.push((at.0, at.1));
        }
    }
    let constant_share = held_share(&constant);
    let measured_share = held_share(&measured);
    eprintln!(
        "corner recurrence share: constant {constant_share:.3} ({} held), measured {measured_share:.3} ({} held)",
        constant.len() - 60,
        measured.len() - 60
    );
    assert!(
        constant_share > 0.8,
        "constant step should repeat near the corner: {constant_share:.3}"
    );
    assert!(
        measured_share < 0.5,
        "measured intervals should spread the held positions: {measured_share:.3}"
    );
}
