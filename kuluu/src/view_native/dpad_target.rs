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
    /// Up and Down both select the own character
    /// (docs/pad-combat-reference-20261228.json, `dpad_up_down`).
    Own,
}

/// An on-screen target and its screen key, the left-to-right order that Tab
/// also steps through. The key is negative left of the screen centre.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScreenTarget {
    pub id: u32,
    pub key: f32,
}

/// On-screen targets, NPCs included, excluding self. Distance does not matter.
pub fn on_screen_targets<P, K>(
    entities: &[WireEntity],
    self_id: Option<u32>,
    project: P,
    screen_key: K,
) -> Vec<ScreenTarget>
where
    P: Fn(Vec3) -> Option<Vec3>,
    K: Fn(Vec3) -> f32,
{
    entities
        .iter()
        .filter(|e| Some(e.id) != self_id && e.is_cycle_candidate())
        .filter_map(|e| {
            let ground = kuluu_render::ffxi_to_bevy(e.pos);
            let visible = TAB_SAMPLE_HEIGHTS.iter().any(|h| {
                project(ground + Vec3::Y * *h).is_some_and(|ndc| {
                    (0.0..=1.0).contains(&ndc.z)
                        && ndc.x.abs() <= CYCLE_NDC_X_LIMIT
                        && ndc.y.abs() <= CYCLE_NDC_Y_LIMIT
                })
            });
            visible.then(|| ScreenTarget {
                id: e.id,
                key: screen_key(ground),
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
    let mut left: Vec<&ScreenTarget> = targets.iter().filter(|t| t.key < 0.0).collect();
    let mut right: Vec<&ScreenTarget> = targets.iter().filter(|t| t.key >= 0.0).collect();
    // Nearest to the centre first on both sides.
    left.sort_by(|a, b| b.key.total_cmp(&a.key));
    right.sort_by(|a, b| a.key.total_cmp(&b.key));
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
        TargetStep::Own => return Some(self_id),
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
            ScreenTarget { id: 54, key: -0.6 },
            ScreenTarget { id: 140, key: -0.2 },
            ScreenTarget { id: 95, key: 0.3 },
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
    fn up_and_down_select_self_from_any_target() {
        for from in [None, Some(SELF), Some(54), Some(95)] {
            assert_eq!(walk(TargetStep::Own, from, 1), [SELF]);
        }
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
        let only_one = [ScreenTarget { id: 95, key: 0.3 }];
        let steps: Vec<_> = (0..3)
            .scan(Some(SELF), |cur, _| {
                *cur = dpad_target_step(&only_one, SELF, *cur, TargetStep::Left);
                *cur
            })
            .collect();
        assert_eq!(steps, [SELF, SELF, SELF]);
    }
}
