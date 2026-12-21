//! D-pad Left and Right target stepping.
//!
//! The reference steps along the on-screen targets sorted by horizontal
//! angle from the camera forward direction, with self as the home slot
//! (docs/gamepad-dpad-left-right-target-order-observations-implement-3471-w201-20261221.json).

use bevy::prelude::*;
use kuluu_snapshot::Entity as WireEntity;

use super::target_selection::model::{CYCLE_NDC_X_LIMIT, CYCLE_NDC_Y_LIMIT, TAB_SAMPLE_HEIGHTS};

/// Which d-pad direction fired.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetStep {
    Left,
    Right,
}

/// An on-screen target and its horizontal screen offset (`ndc.x`), which
/// orders the same way as the angle from the camera forward direction.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScreenTarget {
    pub id: u32,
    pub ndc_x: f32,
}

/// On-screen targets, NPCs included, excluding self. Distance does not matter.
pub fn on_screen_targets<F>(
    entities: &[WireEntity],
    self_id: Option<u32>,
    project: F,
) -> Vec<ScreenTarget>
where
    F: Fn(Vec3) -> Option<Vec3>,
{
    entities
        .iter()
        .filter(|e| Some(e.id) != self_id && e.is_cycle_candidate())
        .filter_map(|e| {
            let ground = kuluu_render::ffxi_to_bevy(e.pos);
            TAB_SAMPLE_HEIGHTS.iter().find_map(|h| {
                let ndc = project(ground + Vec3::Y * *h)?;
                let visible = (0.0..=1.0).contains(&ndc.z)
                    && ndc.x.abs() <= CYCLE_NDC_X_LIMIT
                    && ndc.y.abs() <= CYCLE_NDC_Y_LIMIT;
                visible.then_some(ScreenTarget {
                    id: e.id,
                    ndc_x: ndc.x,
                })
            })
        })
        .collect()
}

/// The target one d-pad press selects. `current` is the present target
/// (`None` when idle); self is the home slot between the two sides.
///
/// Left from self takes the left target nearest the centre, then moves
/// outward, and the press after the outermost returns to self. Right mirrors
/// it. Crossing from one side moves toward the centre, then to the other side.
pub fn dpad_target_step(
    targets: &[ScreenTarget],
    self_id: u32,
    current: Option<u32>,
    step: TargetStep,
) -> Option<u32> {
    let mut left: Vec<&ScreenTarget> = targets.iter().filter(|t| t.ndc_x < 0.0).collect();
    let mut right: Vec<&ScreenTarget> = targets.iter().filter(|t| t.ndc_x >= 0.0).collect();
    // Nearest to the centre first on both sides.
    left.sort_by(|a, b| b.ndc_x.total_cmp(&a.ndc_x));
    right.sort_by(|a, b| a.ndc_x.total_cmp(&b.ndc_x));
    let left: Vec<u32> = left.iter().map(|t| t.id).collect();
    let right: Vec<u32> = right.iter().map(|t| t.id).collect();

    let outward = |side: &[u32], at: usize| side.get(at + 1).copied().unwrap_or(self_id);
    let first = |side: &[u32]| side.first().copied().unwrap_or(self_id);
    let Some(current) = current.filter(|c| *c == self_id || targets.iter().any(|t| t.id == *c))
    else {
        return Some(self_id);
    };
    let (outer, other) = match step {
        TargetStep::Left => (&left, &right),
        TargetStep::Right => (&right, &left),
    };
    if current == self_id {
        return Some(first(outer));
    }
    if let Some(at) = outer.iter().position(|id| *id == current) {
        return Some(outward(outer, at));
    }
    // On the opposite side: step toward the centre, then cross over.
    let at = other.iter().position(|id| *id == current)?;
    Some(match at {
        0 => first(outer),
        _ => other[at - 1],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SELF: u32 = 1;

    /// Three targets: 14.0 left of centre nearest, 5.4 further left, 9.5 right.
    fn line() -> Vec<ScreenTarget> {
        vec![
            ScreenTarget {
                id: 54,
                ndc_x: -0.6,
            },
            ScreenTarget {
                id: 140,
                ndc_x: -0.2,
            },
            ScreenTarget { id: 95, ndc_x: 0.3 },
        ]
    }

    fn walk(step: TargetStep, from: Option<u32>, n: usize) -> Vec<u32> {
        let mut cur = from;
        let mut out = vec![];
        for _ in 0..n {
            cur = dpad_target_step(&line(), SELF, cur, step);
            out.push(cur.unwrap());
        }
        out
    }

    #[test]
    fn idle_either_button_selects_self() {
        assert_eq!(walk(TargetStep::Left, None, 1), [SELF]);
        assert_eq!(walk(TargetStep::Right, None, 1), [SELF]);
    }

    #[test]
    fn left_from_self_goes_nearest_centre_outward_then_self() {
        assert_eq!(walk(TargetStep::Left, Some(SELF), 3), [140, 54, SELF]);
    }

    #[test]
    fn right_from_self_goes_to_the_right_side_then_self() {
        assert_eq!(walk(TargetStep::Right, Some(SELF), 2), [95, SELF]);
    }

    #[test]
    fn crossing_moves_toward_the_centre_then_to_the_other_side() {
        assert_eq!(walk(TargetStep::Right, Some(54), 3), [140, 95, SELF]);
        assert_eq!(walk(TargetStep::Left, Some(95), 2), [140, 54]);
    }

    #[test]
    fn off_screen_targets_are_never_selected() {
        let only_one = [ScreenTarget { id: 95, ndc_x: 0.3 }];
        let steps: Vec<_> = (0..3)
            .scan(Some(SELF), |cur, _| {
                *cur = dpad_target_step(&only_one, SELF, *cur, TargetStep::Left);
                *cur
            })
            .collect();
        assert_eq!(steps, [SELF, SELF, SELF]);
    }
}
