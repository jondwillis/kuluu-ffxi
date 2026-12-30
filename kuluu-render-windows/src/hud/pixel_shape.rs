//! Kuluu-owned flat shapes, drawn as rectangles on a point grid so that they
//! scale with the HUD and do not depend on font glyphs.

use bevy::prelude::*;

use crate::hud::style::{pt, theme};

/// One rectangle of a shape, in points: x, y, width, height.
pub(super) type Span = [f32; 4];

/// A shape node of `width` by `height` points.
pub(super) fn spawn_shape(
    parent: &mut ChildSpawnerCommands,
    width: f32,
    height: f32,
    spans: &[Span],
    color: Color,
) {
    spawn_layers(parent, width, height, spans, &[(0.0, color)]);
}

/// [`spawn_shape`] over a copy of itself in `drop_color`, `drop` points below and right.
pub(super) fn spawn_dropped_shape(
    parent: &mut ChildSpawnerCommands,
    width: f32,
    height: f32,
    spans: &[Span],
    color: Color,
    drop: f32,
    drop_color: Color,
) {
    spawn_layers(
        parent,
        width,
        height,
        spans,
        &[(drop, drop_color), (0.0, color)],
    );
}

/// The spans once per `(offset, colour)` layer, first layer at the back.
fn spawn_layers(
    parent: &mut ChildSpawnerCommands,
    width: f32,
    height: f32,
    spans: &[Span],
    layers: &[(f32, Color)],
) {
    parent
        .spawn(Node {
            width: pt(width),
            height: pt(height),
            flex_shrink: 0.0,
            ..default()
        })
        .with_children(|shape| {
            for &(offset, color) in layers {
                for &[x, y, w, h] in spans {
                    shape.spawn((
                        Node {
                            position_type: PositionType::Absolute,
                            left: pt(x + offset),
                            top: pt(y + offset),
                            width: pt(w),
                            height: pt(h),
                            ..default()
                        },
                        BackgroundColor(color),
                    ));
                }
            }
        });
}

/// A sideways triangle in one-point rows. `rows` is odd, and the middle row
/// is `width` wide.
pub(super) fn side_triangle(width: f32, rows: u8, points_left: bool) -> Vec<Span> {
    let middle = f32::from(rows / 2);
    (0..rows)
        .map(|row| {
            let reach = 1.0 - (f32::from(row) - middle).abs() / (middle + 1.0);
            let w = width * reach;
            let x = if points_left { width - w } else { 0.0 };
            [x, f32::from(row), w, 1.0]
        })
        .collect()
}

/// An up or down triangle in one-point rows, centred, whose `width` side is at the base.
pub(super) fn apex_triangle(width: f32, rows: u8, points_up: bool) -> Vec<Span> {
    (0..rows)
        .map(|row| {
            let step = if points_up { row + 1 } else { rows - row };
            let w = width * f32::from(step) / f32::from(rows);
            [(width - w) / 2.0, f32::from(row), w, 1.0]
        })
        .collect()
}

pub(super) const PAGE_ARROW_WIDTH: f32 = 14.0;
const PAGE_ARROW_ROWS: u8 = 9;

/// A window's page arrow, pointing out from the side it stands on.
#[derive(Component)]
pub(super) struct PageArrow {
    #[cfg_attr(not(test), allow(dead_code, reason = "read by the window tests"))]
    pub(super) points_left: bool,
}

/// A red page arrow placed by `node`.
pub(super) fn spawn_page_arrow(parent: &mut ChildSpawnerCommands, node: Node, points_left: bool) {
    parent
        .spawn((PageArrow { points_left }, node))
        .with_children(|slot| {
            spawn_shape(
                slot,
                PAGE_ARROW_WIDTH,
                f32::from(PAGE_ARROW_ROWS),
                &side_triangle(PAGE_ARROW_WIDTH, PAGE_ARROW_ROWS, points_left),
                theme::DANGER,
            );
        });
}

/// The triangle cut from a top left corner by an angled edge, in one-point
/// rows. It is `size` points wide at the top and one point at the bottom.
pub(super) fn corner_notch(size: u8) -> Vec<Span> {
    (0..size)
        .map(|row| [0.0, f32::from(row), f32::from(size - row), 1.0])
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_corner_notch_narrows_one_point_per_row() {
        assert_eq!(
            corner_notch(3),
            [
                [0.0, 0.0, 3.0, 1.0],
                [0.0, 1.0, 2.0, 1.0],
                [0.0, 2.0, 1.0, 1.0]
            ]
        );
    }

    #[test]
    fn a_side_triangle_is_widest_in_the_middle_and_keeps_its_base_side() {
        let left = side_triangle(18.0, 9, true);
        assert_eq!(left.len(), 9);
        assert_eq!(left[4], [0.0, 4.0, 18.0, 1.0]);
        assert!(left.iter().all(|[x, _, w, _]| (x + w - 18.0).abs() < 1e-4));
        let right = side_triangle(18.0, 9, false);
        assert!(right.iter().all(|[x, ..]| *x == 0.0));
        assert!(right[0][2] < right[4][2]);
    }
}
