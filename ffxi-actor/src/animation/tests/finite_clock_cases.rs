use super::super::{
    LoopParams, MotionClockStep, SkeletonAnimationContext, SkeletonAnimationCoordinator,
    TransitionParams,
};
use super::anim;
use crate::motion_queue::OriginalMotionDelta;

/// Extent, key rate, start key, speed, supplied delta, finite count, key clock, completed.
type ClockRow = (usize, f32, f32, f32, f32, u32, f32, bool);
/// Clip, authored extent, key rate, limit, start key, speed, delta, finite count, key clock, completed.
type LimitRow = (&'static str, usize, f32, f32, f32, f32, f32, u32, f32, bool);

// Original key clocks after one update, from the report that
// docs/skeletal-queue-lifecycle-observations.json identifies (2e1324f).
// Selection: every clock row with start 0.25, delta 0 or 2 and finite count 0 or 1.
const CLOCK_ROWS: [ClockRow; 180] = [
    (1, 0.5, 0.25, -1.0, 0.0, 0, 0.0, false),
    (1, 0.5, 0.25, -1.0, 0.0, 1, 0.0, false),
    (1, 0.5, 0.25, -1.0, 2.0, 0, 0.75, false),
    (1, 0.5, 0.25, -1.0, 2.0, 1, 0.25, true),
    (1, 0.5, 0.25, 0.0, 0.0, 0, 0.25, false),
    (1, 0.5, 0.25, 0.0, 0.0, 1, 0.25, false),
    (1, 0.5, 0.25, 0.0, 2.0, 0, 0.25, false),
    (1, 0.5, 0.25, 0.0, 2.0, 1, 0.25, false),
    (1, 0.5, 0.25, 0.5, 0.0, 0, 0.375, false),
    (1, 0.5, 0.25, 0.5, 0.0, 1, 0.375, false),
    (1, 0.5, 0.25, 0.5, 2.0, 0, 0.5, false),
    (1, 0.5, 0.25, 0.5, 2.0, 1, 0.5, false),
    (1, 0.5, 0.25, 1.0, 0.0, 0, 0.5, false),
    (1, 0.5, 0.25, 1.0, 0.0, 1, 0.5, false),
    (1, 0.5, 0.25, 1.0, 2.0, 0, 0.75, false),
    (1, 0.5, 0.25, 1.0, 2.0, 1, 0.75, false),
    (1, 0.5, 0.25, 2.0, 0.0, 0, 0.75, false),
    (1, 0.5, 0.25, 2.0, 0.0, 1, 0.75, false),
    (1, 0.5, 0.25, 2.0, 2.0, 0, 0.25, false),
    (1, 0.5, 0.25, 2.0, 2.0, 1, 0.25, true),
    (1, 1.0, 0.25, -1.0, 0.0, 0, 0.75, false),
    (1, 1.0, 0.25, -1.0, 0.0, 1, 0.25, true),
    (1, 1.0, 0.25, -1.0, 2.0, 0, 0.25, false),
    (1, 1.0, 0.25, -1.0, 2.0, 1, 0.25, true),
    (1, 1.0, 0.25, 0.0, 0.0, 0, 0.25, false),
    (1, 1.0, 0.25, 0.0, 0.0, 1, 0.25, false),
    (1, 1.0, 0.25, 0.0, 2.0, 0, 0.25, false),
    (1, 1.0, 0.25, 0.0, 2.0, 1, 0.25, false),
    (1, 1.0, 0.25, 0.5, 0.0, 0, 0.5, false),
    (1, 1.0, 0.25, 0.5, 0.0, 1, 0.5, false),
    (1, 1.0, 0.25, 0.5, 2.0, 0, 0.75, false),
    (1, 1.0, 0.25, 0.5, 2.0, 1, 0.75, false),
    (1, 1.0, 0.25, 1.0, 0.0, 0, 0.75, false),
    (1, 1.0, 0.25, 1.0, 0.0, 1, 0.75, false),
    (1, 1.0, 0.25, 1.0, 2.0, 0, 0.25, false),
    (1, 1.0, 0.25, 1.0, 2.0, 1, 0.25, true),
    (1, 1.0, 0.25, 2.0, 0.0, 0, 0.25, false),
    (1, 1.0, 0.25, 2.0, 0.0, 1, 0.25, true),
    (1, 1.0, 0.25, 2.0, 2.0, 0, 0.25, false),
    (1, 1.0, 0.25, 2.0, 2.0, 1, 0.25, true),
    (1, 2.0, 0.25, -1.0, 0.0, 0, 0.25, false),
    (1, 2.0, 0.25, -1.0, 0.0, 1, 0.25, true),
    (1, 2.0, 0.25, -1.0, 2.0, 0, 0.25, false),
    (1, 2.0, 0.25, -1.0, 2.0, 1, 0.25, true),
    (1, 2.0, 0.25, 0.0, 0.0, 0, 0.25, false),
    (1, 2.0, 0.25, 0.0, 0.0, 1, 0.25, false),
    (1, 2.0, 0.25, 0.0, 2.0, 0, 0.25, false),
    (1, 2.0, 0.25, 0.0, 2.0, 1, 0.25, false),
    (1, 2.0, 0.25, 0.5, 0.0, 0, 0.75, false),
    (1, 2.0, 0.25, 0.5, 0.0, 1, 0.75, false),
    (1, 2.0, 0.25, 0.5, 2.0, 0, 0.25, false),
    (1, 2.0, 0.25, 0.5, 2.0, 1, 0.25, true),
    (1, 2.0, 0.25, 1.0, 0.0, 0, 0.25, false),
    (1, 2.0, 0.25, 1.0, 0.0, 1, 0.25, true),
    (1, 2.0, 0.25, 1.0, 2.0, 0, 0.25, false),
    (1, 2.0, 0.25, 1.0, 2.0, 1, 0.25, true),
    (1, 2.0, 0.25, 2.0, 0.0, 0, 0.25, false),
    (1, 2.0, 0.25, 2.0, 0.0, 1, 0.25, true),
    (1, 2.0, 0.25, 2.0, 2.0, 0, 0.25, false),
    (1, 2.0, 0.25, 2.0, 2.0, 1, 0.25, true),
    (2, 0.5, 0.25, -1.0, 0.0, 0, 0.0, false),
    (2, 0.5, 0.25, -1.0, 0.0, 1, 0.0, false),
    (2, 0.5, 0.25, -1.0, 2.0, 0, 1.75, false),
    (2, 0.5, 0.25, -1.0, 2.0, 1, 0.25, true),
    (2, 0.5, 0.25, 0.0, 0.0, 0, 0.25, false),
    (2, 0.5, 0.25, 0.0, 0.0, 1, 0.25, false),
    (2, 0.5, 0.25, 0.0, 2.0, 0, 0.25, false),
    (2, 0.5, 0.25, 0.0, 2.0, 1, 0.25, false),
    (2, 0.5, 0.25, 0.5, 0.0, 0, 0.375, false),
    (2, 0.5, 0.25, 0.5, 0.0, 1, 0.375, false),
    (2, 0.5, 0.25, 0.5, 2.0, 0, 0.5, false),
    (2, 0.5, 0.25, 0.5, 2.0, 1, 0.5, false),
    (2, 0.5, 0.25, 1.0, 0.0, 0, 0.5, false),
    (2, 0.5, 0.25, 1.0, 0.0, 1, 0.5, false),
    (2, 0.5, 0.25, 1.0, 2.0, 0, 0.75, false),
    (2, 0.5, 0.25, 1.0, 2.0, 1, 0.75, false),
    (2, 0.5, 0.25, 2.0, 0.0, 0, 0.75, false),
    (2, 0.5, 0.25, 2.0, 0.0, 1, 0.75, false),
    (2, 0.5, 0.25, 2.0, 2.0, 0, 1.25, false),
    (2, 0.5, 0.25, 2.0, 2.0, 1, 1.25, false),
    (2, 1.0, 0.25, -1.0, 0.0, 0, 1.25, false),
    (2, 1.0, 0.25, -1.0, 0.0, 1, 1.25, false),
    (2, 1.0, 0.25, -1.0, 2.0, 0, 1.25, false),
    (2, 1.0, 0.25, -1.0, 2.0, 1, 1.25, false),
    (2, 1.0, 0.25, 0.0, 0.0, 0, 1.25, false),
    (2, 1.0, 0.25, 0.0, 0.0, 1, 1.25, false),
    (2, 1.0, 0.25, 0.0, 2.0, 0, 1.25, false),
    (2, 1.0, 0.25, 0.0, 2.0, 1, 1.25, false),
    (2, 1.0, 0.25, 0.5, 0.0, 0, 1.25, false),
    (2, 1.0, 0.25, 0.5, 0.0, 1, 1.25, false),
    (2, 1.0, 0.25, 0.5, 2.0, 0, 1.25, false),
    (2, 1.0, 0.25, 0.5, 2.0, 1, 1.25, false),
    (2, 1.0, 0.25, 1.0, 0.0, 0, 1.25, false),
    (2, 1.0, 0.25, 1.0, 0.0, 1, 1.25, false),
    (2, 1.0, 0.25, 1.0, 2.0, 0, 1.25, false),
    (2, 1.0, 0.25, 1.0, 2.0, 1, 1.25, false),
    (2, 1.0, 0.25, 2.0, 0.0, 0, 1.25, false),
    (2, 1.0, 0.25, 2.0, 0.0, 1, 1.25, false),
    (2, 1.0, 0.25, 2.0, 2.0, 0, 1.25, false),
    (2, 1.0, 0.25, 2.0, 2.0, 1, 1.25, false),
    (2, 2.0, 0.25, -1.0, 0.0, 0, 1.25, false),
    (2, 2.0, 0.25, -1.0, 0.0, 1, 0.25, true),
    (2, 2.0, 0.25, -1.0, 2.0, 0, 0.25, false),
    (2, 2.0, 0.25, -1.0, 2.0, 1, 0.25, true),
    (2, 2.0, 0.25, 0.0, 0.0, 0, 0.25, false),
    (2, 2.0, 0.25, 0.0, 0.0, 1, 0.25, false),
    (2, 2.0, 0.25, 0.0, 2.0, 0, 0.25, false),
    (2, 2.0, 0.25, 0.0, 2.0, 1, 0.25, false),
    (2, 2.0, 0.25, 0.5, 0.0, 0, 0.75, false),
    (2, 2.0, 0.25, 0.5, 0.0, 1, 0.75, false),
    (2, 2.0, 0.25, 0.5, 2.0, 0, 1.25, false),
    (2, 2.0, 0.25, 0.5, 2.0, 1, 1.25, false),
    (2, 2.0, 0.25, 1.0, 0.0, 0, 1.25, false),
    (2, 2.0, 0.25, 1.0, 0.0, 1, 1.25, false),
    (2, 2.0, 0.25, 1.0, 2.0, 0, 0.25, false),
    (2, 2.0, 0.25, 1.0, 2.0, 1, 0.25, true),
    (2, 2.0, 0.25, 2.0, 0.0, 0, 0.25, false),
    (2, 2.0, 0.25, 2.0, 0.0, 1, 0.25, true),
    (2, 2.0, 0.25, 2.0, 2.0, 0, 0.25, false),
    (2, 2.0, 0.25, 2.0, 2.0, 1, 0.25, true),
    (3, 0.5, 0.25, -1.0, 0.0, 0, 0.0, false),
    (3, 0.5, 0.25, -1.0, 0.0, 1, 0.0, false),
    (3, 0.5, 0.25, -1.0, 2.0, 0, 2.75, false),
    (3, 0.5, 0.25, -1.0, 2.0, 1, 0.25, true),
    (3, 0.5, 0.25, 0.0, 0.0, 0, 0.25, false),
    (3, 0.5, 0.25, 0.0, 0.0, 1, 0.25, false),
    (3, 0.5, 0.25, 0.0, 2.0, 0, 0.25, false),
    (3, 0.5, 0.25, 0.0, 2.0, 1, 0.25, false),
    (3, 0.5, 0.25, 0.5, 0.0, 0, 0.375, false),
    (3, 0.5, 0.25, 0.5, 0.0, 1, 0.375, false),
    (3, 0.5, 0.25, 0.5, 2.0, 0, 0.5, false),
    (3, 0.5, 0.25, 0.5, 2.0, 1, 0.5, false),
    (3, 0.5, 0.25, 1.0, 0.0, 0, 0.5, false),
    (3, 0.5, 0.25, 1.0, 0.0, 1, 0.5, false),
    (3, 0.5, 0.25, 1.0, 2.0, 0, 0.75, false),
    (3, 0.5, 0.25, 1.0, 2.0, 1, 0.75, false),
    (3, 0.5, 0.25, 2.0, 0.0, 0, 0.75, false),
    (3, 0.5, 0.25, 2.0, 0.0, 1, 0.75, false),
    (3, 0.5, 0.25, 2.0, 2.0, 0, 1.25, false),
    (3, 0.5, 0.25, 2.0, 2.0, 1, 1.25, false),
    (3, 1.0, 0.25, -1.0, 0.0, 0, 2.75, false),
    (3, 1.0, 0.25, -1.0, 0.0, 1, 0.25, true),
    (3, 1.0, 0.25, -1.0, 2.0, 0, 2.25, false),
    (3, 1.0, 0.25, -1.0, 2.0, 1, 0.25, true),
    (3, 1.0, 0.25, 0.0, 0.0, 0, 0.25, false),
    (3, 1.0, 0.25, 0.0, 0.0, 1, 0.25, false),
    (3, 1.0, 0.25, 0.0, 2.0, 0, 0.25, false),
    (3, 1.0, 0.25, 0.0, 2.0, 1, 0.25, false),
    (3, 1.0, 0.25, 0.5, 0.0, 0, 0.5, false),
    (3, 1.0, 0.25, 0.5, 0.0, 1, 0.5, false),
    (3, 1.0, 0.25, 0.5, 2.0, 0, 0.75, false),
    (3, 1.0, 0.25, 0.5, 2.0, 1, 0.75, false),
    (3, 1.0, 0.25, 1.0, 0.0, 0, 0.75, false),
    (3, 1.0, 0.25, 1.0, 0.0, 1, 0.75, false),
    (3, 1.0, 0.25, 1.0, 2.0, 0, 1.25, false),
    (3, 1.0, 0.25, 1.0, 2.0, 1, 1.25, false),
    (3, 1.0, 0.25, 2.0, 0.0, 0, 1.25, false),
    (3, 1.0, 0.25, 2.0, 0.0, 1, 1.25, false),
    (3, 1.0, 0.25, 2.0, 2.0, 0, 2.25, false),
    (3, 1.0, 0.25, 2.0, 2.0, 1, 2.25, false),
    (3, 2.0, 0.25, -1.0, 0.0, 0, 2.25, false),
    (3, 2.0, 0.25, -1.0, 0.0, 1, 0.25, true),
    (3, 2.0, 0.25, -1.0, 2.0, 0, 1.25, false),
    (3, 2.0, 0.25, -1.0, 2.0, 1, 0.25, true),
    (3, 2.0, 0.25, 0.0, 0.0, 0, 0.25, false),
    (3, 2.0, 0.25, 0.0, 0.0, 1, 0.25, false),
    (3, 2.0, 0.25, 0.0, 2.0, 0, 0.25, false),
    (3, 2.0, 0.25, 0.0, 2.0, 1, 0.25, false),
    (3, 2.0, 0.25, 0.5, 0.0, 0, 0.75, false),
    (3, 2.0, 0.25, 0.5, 0.0, 1, 0.75, false),
    (3, 2.0, 0.25, 0.5, 2.0, 0, 1.25, false),
    (3, 2.0, 0.25, 0.5, 2.0, 1, 1.25, false),
    (3, 2.0, 0.25, 1.0, 0.0, 0, 1.25, false),
    (3, 2.0, 0.25, 1.0, 0.0, 1, 1.25, false),
    (3, 2.0, 0.25, 1.0, 2.0, 0, 2.25, false),
    (3, 2.0, 0.25, 1.0, 2.0, 1, 2.25, false),
    (3, 2.0, 0.25, 2.0, 0.0, 0, 2.25, false),
    (3, 2.0, 0.25, 2.0, 0.0, 1, 2.25, false),
    (3, 2.0, 0.25, 2.0, 2.0, 0, 1.25, false),
    (3, 2.0, 0.25, 2.0, 2.0, 1, 0.25, true),
];

// Explicit limit controls from the same report. Bit patterns keep the neighbouring f32 limits exact.
// Selection: start 0.25, speed 0 or 1, delta 2 and no finite count, plus every at00 row.
const LIMIT_ROWS: [LimitRow; 30] = [
    (
        "ded0",
        26,
        0.5,
        f32::from_bits(0x0),
        0.25,
        0.0,
        2.0,
        0,
        0.25,
        false,
    ),
    (
        "ded0",
        26,
        0.5,
        f32::from_bits(0x0),
        0.25,
        1.0,
        2.0,
        0,
        0.75,
        false,
    ),
    (
        "ded0",
        26,
        0.5,
        f32::from_bits(0x3f800000),
        0.25,
        0.0,
        2.0,
        0,
        0.25,
        false,
    ),
    (
        "ded0",
        26,
        0.5,
        f32::from_bits(0x3f800000),
        0.25,
        1.0,
        2.0,
        0,
        0.75,
        false,
    ),
    (
        "ded0",
        26,
        0.5,
        f32::from_bits(0x40000000),
        0.25,
        0.0,
        2.0,
        0,
        0.25,
        false,
    ),
    (
        "ded0",
        26,
        0.5,
        f32::from_bits(0x40000000),
        0.25,
        1.0,
        2.0,
        0,
        0.75,
        false,
    ),
    (
        "ded0",
        26,
        0.5,
        f32::from_bits(0x40400000),
        0.25,
        0.0,
        2.0,
        0,
        0.25,
        false,
    ),
    (
        "ded0",
        26,
        0.5,
        f32::from_bits(0x40400000),
        0.25,
        1.0,
        2.0,
        0,
        0.75,
        false,
    ),
    (
        "ded0",
        26,
        0.5,
        f32::from_bits(0x3fffffff),
        0.25,
        0.0,
        2.0,
        0,
        0.25,
        false,
    ),
    (
        "ded0",
        26,
        0.5,
        f32::from_bits(0x3fffffff),
        0.25,
        1.0,
        2.0,
        0,
        0.75,
        false,
    ),
    (
        "ded0",
        26,
        0.5,
        f32::from_bits(0x40000001),
        0.25,
        0.0,
        2.0,
        0,
        0.25,
        false,
    ),
    (
        "ded0",
        26,
        0.5,
        f32::from_bits(0x40000001),
        0.25,
        1.0,
        2.0,
        0,
        0.75,
        false,
    ),
    (
        "idl1",
        2,
        1.0,
        f32::from_bits(0x0),
        0.25,
        0.0,
        2.0,
        0,
        1.25,
        false,
    ),
    (
        "idl1",
        2,
        1.0,
        f32::from_bits(0x0),
        0.25,
        1.0,
        2.0,
        0,
        1.25,
        false,
    ),
    (
        "idl1",
        2,
        1.0,
        f32::from_bits(0x3f800000),
        0.25,
        0.0,
        2.0,
        0,
        0.25,
        false,
    ),
    (
        "idl1",
        2,
        1.0,
        f32::from_bits(0x3f800000),
        0.25,
        1.0,
        2.0,
        0,
        0.25,
        false,
    ),
    (
        "idl1",
        2,
        1.0,
        f32::from_bits(0x40000000),
        0.25,
        0.0,
        2.0,
        0,
        1.25,
        false,
    ),
    (
        "idl1",
        2,
        1.0,
        f32::from_bits(0x40000000),
        0.25,
        1.0,
        2.0,
        0,
        1.25,
        false,
    ),
    (
        "idl1",
        2,
        1.0,
        f32::from_bits(0x40400000),
        0.25,
        0.0,
        2.0,
        0,
        0.25,
        false,
    ),
    (
        "idl1",
        2,
        1.0,
        f32::from_bits(0x40400000),
        0.25,
        1.0,
        2.0,
        0,
        1.25,
        false,
    ),
    (
        "idl1",
        2,
        1.0,
        f32::from_bits(0x3fffffff),
        0.25,
        0.0,
        2.0,
        0,
        0.25,
        false,
    ),
    (
        "idl1",
        2,
        1.0,
        f32::from_bits(0x3fffffff),
        0.25,
        1.0,
        2.0,
        0,
        1.25,
        false,
    ),
    (
        "idl1",
        2,
        1.0,
        f32::from_bits(0x40000001),
        0.25,
        0.0,
        2.0,
        0,
        0.25,
        false,
    ),
    (
        "idl1",
        2,
        1.0,
        f32::from_bits(0x40000001),
        0.25,
        1.0,
        2.0,
        0,
        1.25,
        false,
    ),
    (
        "at00",
        49,
        1.0,
        f32::from_bits(0x40000000),
        0.0,
        0.0,
        1.0,
        0,
        1.0,
        false,
    ),
    (
        "at00",
        49,
        1.0,
        f32::from_bits(0x40000000),
        0.0,
        0.0,
        2.0,
        0,
        1.0,
        false,
    ),
    (
        "at00",
        49,
        1.0,
        f32::from_bits(0x40000000),
        0.0,
        1.0,
        1.0,
        0,
        1.0,
        false,
    ),
    (
        "at00",
        49,
        1.0,
        f32::from_bits(0x40000000),
        0.0,
        1.0,
        2.0,
        0,
        1.0,
        false,
    ),
    (
        "at00",
        49,
        1.0,
        f32::from_bits(0x40000000),
        0.0,
        2.0,
        1.0,
        0,
        1.0,
        false,
    ),
    (
        "at00",
        49,
        1.0,
        f32::from_bits(0x40000000),
        0.0,
        2.0,
        2.0,
        0,
        1.0,
        false,
    ),
];

fn original(delta: f32) -> MotionClockStep {
    MotionClockStep::Original {
        delta: OriginalMotionDelta::new(delta).unwrap(),
        clock_open: true,
    }
}

fn gated(delta: f32) -> MotionClockStep {
    MotionClockStep::Original {
        delta: OriginalMotionDelta::new(delta).unwrap(),
        clock_open: false,
    }
}

fn context(
    id: &str,
    extent: usize,
    rate: f32,
    start: f32,
    speed: f32,
    loops: u32,
) -> SkeletonAnimationContext {
    let mut ctx = SkeletonAnimationContext::new(
        anim(id, extent + 1, rate),
        LoopParams {
            loop_duration: None,
            num_loops: (loops > 0).then_some(loops),
            low_priority: false,
        },
        None,
    );
    ctx.current_frame = start / rate;
    ctx.playback_rate = speed;
    ctx
}

fn key_clock(ctx: &SkeletonAnimationContext) -> f32 {
    ctx.current_frame * ctx.animation.key_frame_duration
}

#[test]
fn original_updates_match_the_recorded_clock_selection_rows() {
    for (extent, rate, start, speed, delta, loops, expected, completed) in CLOCK_ROWS {
        let mut ctx = context("ded0", extent, rate, start, speed, loops);
        ctx.step(original(delta));
        let row = (extent, rate, speed, delta, loops);
        assert!(
            (key_clock(&ctx) - expected).abs() < 1e-5,
            "{row:?}: key clock {} not {expected}",
            key_clock(&ctx)
        );
        assert_eq!(ctx.is_finished_one_shot(), completed, "{row:?}");
    }
}

#[test]
fn explicit_limits_select_the_fixed_key_branch_only_at_exactly_two_keys() {
    for (clip, extent, rate, limit, start, speed, delta, loops, expected, completed) in LIMIT_ROWS {
        let mut ctx = context(clip, extent, rate, start, speed, loops).with_clock_limit(limit);
        ctx.step(original(delta));
        let row = (clip, limit, speed, delta);
        assert!(
            (key_clock(&ctx) - expected).abs() < 1e-5,
            "{row:?}: key clock {} not {expected}",
            key_clock(&ctx)
        );
        assert_eq!(ctx.is_finished_one_shot(), completed, "{row:?}");
    }
}

/// The twelve installed cor0 cases: two key samples, unit rate, one update crossing several cycles.
#[test]
fn a_multi_cycle_cor0_update_consumes_one_finite_count() {
    for loops in [2, 3] {
        for speed in [1.0, 2.0] {
            for delta in [4.0, 8.0, 16.0] {
                let mut ctx = context("cor0", 1, 1.0, 0.0, speed, loops);
                ctx.step(original(delta));
                assert_eq!(key_clock(&ctx), 0.0);
                assert_eq!(ctx.loop_counter, 1, "{loops} {speed} {delta}");
                assert!(!ctx.is_finished_one_shot());
            }
        }
    }
    let mut ctx = context("cor0", 1, 1.0, 0.0, 1.0, 2);
    ctx.advance(4.0);
    assert!(
        !ctx.is_finished_one_shot(),
        "host-frame steps share the rule"
    );
    ctx.current_frame = 0.5;
    ctx.step(original(8.0));
    assert!(ctx.is_finished_one_shot());
    assert_eq!(
        ctx.current_frame, 0.5,
        "the final crossing holds its sample"
    );
    ctx.step(original(8.0));
    assert_eq!((ctx.current_frame, ctx.loop_counter), (0.5, 2));
}

#[test]
fn a_reverse_multi_cycle_update_consumes_one_finite_count() {
    let mut ctx = context("cor0", 1, 1.0, 0.25, -1.0, 3);
    ctx.step(original(16.0));
    assert!((key_clock(&ctx) - 0.25).abs() < 1e-6);
    assert_eq!(ctx.loop_counter, 1);
    assert!(!ctx.is_finished_one_shot());
}

#[test]
fn two_key_unit_rate_updates_step_one_key_and_host_frames_keep_scaling() {
    let mut ctx = context("idl1", 2, 1.0, 0.0, 1.0, 0);
    ctx.step(original(1.0));
    assert_eq!(
        key_clock(&ctx),
        1.0,
        "the original update is a half-unit step"
    );
    let mut host = context("idl1", 2, 1.0, 0.0, 1.0, 0);
    host.advance(0.5);
    assert_eq!(
        key_clock(&host),
        0.5,
        "host-frame timing stays proportional"
    );
    let mut zero = context("idl1", 2, 1.0, 0.25, 0.0, 0);
    zero.step(original(1.0));
    assert_eq!(
        key_clock(&zero),
        1.25,
        "speed zero does not suppress the branch"
    );
    zero.step(original(16.0));
    assert_eq!(key_clock(&zero), 0.25, "unlimited two-key clocks wrap");
}

#[test]
fn closed_clock_gates_hold_two_key_clocks_while_cleanup_time_continues() {
    let mut ctx = context("idl1", 2, 1.0, 0.25, 1.0, 0);
    ctx.step(gated(1.0));
    ctx.step(gated(2.0));
    assert_eq!(key_clock(&ctx), 0.25);
    assert_eq!(ctx.total_life_time, 1.5);
    ctx.step(original(1.0));
    assert_eq!(key_clock(&ctx), 1.25);
}

#[test]
fn half_unit_original_updates_hold_the_last_sample_on_completion() {
    let mut ctx = context("at00", 49, 1.0, 0.0, 1.0, 1);
    for _ in 0..97 {
        ctx.step(original(1.0));
    }
    assert!(!ctx.is_finished_one_shot());
    ctx.step(original(1.0));
    assert!(ctx.is_finished_one_shot());
    assert_eq!(key_clock(&ctx), 48.5);
    assert_eq!(ctx.get_joint_transform(0).unwrap().translation[0], 485.0);
    for _ in 0..3 {
        ctx.step(original(1.0));
    }
    assert_eq!((key_clock(&ctx), ctx.loop_counter), (48.5, 1));
}

#[test]
fn coordinator_steps_blend_time_through_a_closed_clock_gate() {
    let mut coord = SkeletonAnimationCoordinator::new();
    let blend = TransitionParams {
        transition_in_time: 2.0,
        transition_out_time: 2.0,
        ..Default::default()
    };
    let loops = LoopParams::low_priority_loop();
    coord.register_animation(anim("wlk0", 5, 1.0), loops, Some(blend.clone()), |_| true);
    coord.step(original(2.0));
    coord.register_animation(anim("idl0", 3, 1.0), loops, Some(blend), |_| true);
    coord.step(gated(2.0));
    let animator = coord.animations[0].as_ref().unwrap();
    let fade = animator.transition.as_ref().unwrap();
    assert_eq!(fade.progress(), 1.0);
    assert_eq!(fade.next.current_frame, 0.0);
    coord.step(original(2.0));
    let animator = coord.animations[0].as_ref().unwrap();
    assert!(animator.transition.is_none());
    assert_eq!(
        animator.current_animation.as_ref().unwrap().current_frame,
        1.0
    );
}
