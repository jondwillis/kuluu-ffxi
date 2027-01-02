//! Elements that lean while their path bends
//! (docs/charts/effects-stages-and-commands-ignored.md, "Banking").

use super::*;
use std::f32::consts::{PI, TAU};

/// The travel of an element since its last bank update, in DAT axes.
#[derive(Clone, Copy, Default)]
pub(super) struct Bank {
    travel: Vec3,
    frames: f32,
    /// The bearing of the last completed update. `None` before the first one and after an update
    /// without horizontal movement.
    bearing: Option<f32>,
    /// The change of bearing in the last completed update.
    turn: f32,
}

impl Bank {
    /// Adds the travel of one step. The reference compares the travel of whole ticks, and the
    /// factors belong to that tick, so shorter steps collect until a tick is full.
    fn step(&mut self, travel: Vec3, frames: f32) {
        self.travel += travel;
        self.frames += frames;
        if self.frames < REFERENCE_TICK_FRAMES - TICK_SLACK {
            return;
        }
        let bearing = (self.travel.x != 0.0 || self.travel.z != 0.0)
            .then(|| self.travel.z.atan2(self.travel.x));
        self.turn = match (self.bearing, bearing) {
            (Some(before), Some(now)) => {
                wrap_once(now - before) * REFERENCE_TICK_FRAMES / self.frames
            }
            _ => 0.0,
        };
        *self = Bank {
            bearing,
            turn: self.turn,
            ..Bank::default()
        };
    }
}

/// The part of a tick that rounding can take off a run of shorter steps.
const TICK_SLACK: f32 = 1.0e-3;

/// Brings an angle back by one whole turn when it is outside the half turn on either side.
fn wrap_once(angle: f32) -> f32 {
    if angle > PI {
        angle - TAU
    } else if angle < -PI {
        angle + TAU
    } else {
        angle
    }
}

/// Banks the elements from `first` on, whose places before this update are `before`.
pub(super) fn advance(g: &mut LiveGenerator, first: usize, before: &[Vec3], frames: f32) {
    let Some(factors) = g.def.turn_bank else {
        return;
    };
    for (i, before) in (first..).zip(before) {
        let p = &g.particles[i];
        if p.ended {
            continue;
        }
        let travel = (track_local(g, p, particle_progress(p)) - *before) * g.vel_basis;
        let p = &mut g.particles[i];
        p.bank.step(travel, frames);
        for (axis, factor) in factors.into_iter().enumerate() {
            if factor != 0.0 {
                p.rotation[axis] = wrap_once(factor * p.bank.turn);
            }
        }
    }
}
