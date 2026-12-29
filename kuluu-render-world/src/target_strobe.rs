use std::f32::consts::PI;

use bevy::prelude::*;

use kuluu_render_actors::ffxi_actor_render::FfxiRenderActor;
use kuluu_render_actors::scene::Target;
use kuluu_render_gfx::skinned_ffxi_material::{FfxiInstance, FfxiSkinRegistry};

use crate::actor_marks::{ActorMarksSet, MarkedActors};

const STROBE_DURATION: f32 = 2.1;

const STROBE_PULSES: f32 = 3.0;

const STROBE_PEAK: f32 = 0.6;

/// Seconds per brightness cycle of the sub-target pulse, measured on the reference
/// (docs/config-targeting-paired-observations-20261202.json case A).
const SUB_TARGET_PERIOD: f32 = 0.72;

/// Amount added to the actor's lit colour at the bottom and top of the sub-target cycle.
/// An addition before the texture stage multiplies a dim actor far more than a bright
/// one, as the reference does (docs/config-targeting-paired-observations-20261202.json
/// case A in daylight,
/// docs/target-expressions-and-font-colour-paired-observations-implement-0e8f-w68-20261224.json
/// at night).
const SUB_TARGET_TROUGH: f32 = 0.0;
const SUB_TARGET_PEAK: f32 = 0.5;

/// Applied Target Expressions switch: OFF marks and pulses no actor ([`crate::actor_marks`]).
/// `ClientOptions` reads and writes it through its consumer slot.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq)]
pub struct TargetExpressions(pub bool);

impl Default for TargetExpressions {
    fn default() -> Self {
        Self(true)
    }
}

/// Pulses the newly selected actor's material highlight, then clears it.
/// It reads [`Target`] and submits no command. The baseline profile omits it.
pub struct TargetHighlightPlugin;

impl Plugin for TargetHighlightPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<StrobeState>()
            .add_systems(Update, target_strobe_system);
    }
}

/// Pulses the model of the actor under a command's cursor for as long as
/// [`MarkedActors::cursor_pulse`] names it. It submits no command.
pub struct SubTargetPulsePlugin;

impl Plugin for SubTargetPulsePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MarkedActors>()
            .add_systems(Update, sub_target_pulse_system.after(ActorMarksSet));
    }
}

#[derive(Resource, Default)]
pub struct StrobeState {
    last_target: Option<u32>,
    active: Option<u32>,
    elapsed: f32,
}

pub fn strobe_intensity(elapsed: f32) -> f32 {
    let t = (elapsed / STROBE_DURATION).clamp(0.0, 1.0);
    (t * STROBE_PULSES * PI).sin().abs() * STROBE_PEAK
}

/// The actor the sub-target pulse marks, and how far into its cycle it is.
#[derive(Default)]
pub struct SubTargetPulse {
    id: Option<u32>,
    elapsed: f32,
}

impl SubTargetPulse {
    /// Moves the pulse to the marked actor, from the start of a cycle, or runs it on by
    /// `seconds`. Returns the actor that lost it.
    fn follow(&mut self, marked: Option<u32>, seconds: f32) -> Option<u32> {
        if self.id == marked {
            self.elapsed += seconds;
            return None;
        }
        self.elapsed = 0.0;
        std::mem::replace(&mut self.id, marked)
    }
}

/// The lit-colour addition at `elapsed` seconds into a sub-target cycle.
pub fn sub_target_lift(elapsed: f32) -> f32 {
    let phase = (elapsed / SUB_TARGET_PERIOD).fract();
    let triangle = 1.0 - (2.0 * phase - 1.0).abs();
    SUB_TARGET_TROUGH + (SUB_TARGET_PEAK - SUB_TARGET_TROUGH) * triangle
}

fn sub_target_pulse_system(
    time: Res<Time>,
    marks: Res<MarkedActors>,
    mut pulse: Local<SubTargetPulse>,
    q_actors: Query<&FfxiRenderActor>,
    mut registry: ResMut<FfxiSkinRegistry>,
) {
    if let Some(old) = pulse.follow(marks.cursor_pulse(), time.delta_secs()) {
        set_actor_lift(old, 0.0, &q_actors, &mut registry);
    }
    if let Some(id) = pulse.id {
        set_actor_lift(id, sub_target_lift(pulse.elapsed), &q_actors, &mut registry);
    }
}

pub fn target_strobe_system(
    time: Res<Time>,
    target: Res<Target>,
    mut state: ResMut<StrobeState>,
    q_actors: Query<&FfxiRenderActor>,
    mut registry: ResMut<FfxiSkinRegistry>,
) {
    let cur = target.id;
    if state.last_target != cur {
        if let Some(old) = state.active.take() {
            set_actor_highlight(old, 0.0, &q_actors, &mut registry);
        }
        state.last_target = cur;
        state.active = cur;
        state.elapsed = 0.0;
    }

    let Some(id) = state.active else {
        return;
    };

    state.elapsed += time.delta_secs();
    if state.elapsed >= STROBE_DURATION {
        set_actor_highlight(id, 0.0, &q_actors, &mut registry);
        state.active = None;
        return;
    }

    set_actor_highlight(
        id,
        strobe_intensity(state.elapsed),
        &q_actors,
        &mut registry,
    );
}

fn set_actor_highlight(
    world_id: u32,
    value: f32,
    q_actors: &Query<&FfxiRenderActor>,
    registry: &mut FfxiSkinRegistry,
) {
    for_each_actor_instance(world_id, q_actors, registry, |instance| {
        instance.flags.w = value;
    });
}

fn set_actor_lift(
    world_id: u32,
    value: f32,
    q_actors: &Query<&FfxiRenderActor>,
    registry: &mut FfxiSkinRegistry,
) {
    for_each_actor_instance(world_id, q_actors, registry, |instance| {
        instance.select_lift = value;
    });
}

fn for_each_actor_instance(
    world_id: u32,
    q_actors: &Query<&FfxiRenderActor>,
    registry: &mut FfxiSkinRegistry,
    mut apply: impl FnMut(&mut FfxiInstance),
) {
    for actor in q_actors {
        if actor.world_id != world_id {
            continue;
        }
        for &slot in actor.instance_slots() {
            apply(registry.instance_mut(slot));
        }
        break;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sub_target_lift_is_a_triangle_with_the_measured_period() {
        assert!((sub_target_lift(0.0) - SUB_TARGET_TROUGH).abs() < 1e-6);
        assert!((sub_target_lift(SUB_TARGET_PERIOD / 2.0) - SUB_TARGET_PEAK).abs() < 1e-6);
        let quarter = sub_target_lift(SUB_TARGET_PERIOD / 4.0);
        assert!((quarter - (SUB_TARGET_TROUGH + SUB_TARGET_PEAK) / 2.0).abs() < 1e-6);
        assert!((sub_target_lift(3.0 * SUB_TARGET_PERIOD) - SUB_TARGET_TROUGH).abs() < 1e-4);
    }

    #[test]
    fn the_peak_lift_multiplies_a_dim_actor_more_than_a_bright_one() {
        let gain = |lit: f32| (lit + SUB_TARGET_PEAK).min(1.0) / lit;
        assert!(
            (2.0..2.4).contains(&gain(0.42)),
            "night monster: {}",
            gain(0.42)
        );
        assert!(
            (1.4..1.55).contains(&gain(0.68)),
            "day actor: {}",
            gain(0.68)
        );
        assert_eq!(
            (0.42 + SUB_TARGET_TROUGH) / 0.42,
            1.0,
            "trough leaves it as lit"
        );
    }

    #[test]
    fn the_pulse_starts_over_on_each_marked_actor_and_ends_with_the_mark() {
        let mut pulse = SubTargetPulse::default();
        assert_eq!(pulse.follow(Some(7), 0.1), None);
        assert_eq!((pulse.id, pulse.elapsed), (Some(7), 0.0));
        assert_eq!(pulse.follow(Some(7), 0.1), None);
        assert_eq!(pulse.elapsed, 0.1);
        assert_eq!(
            pulse.follow(Some(9), 0.1),
            Some(7),
            "the old actor is reset"
        );
        assert_eq!((pulse.id, pulse.elapsed), (Some(9), 0.0));
        assert_eq!(pulse.follow(None, 0.1), Some(9));
        assert_eq!(pulse.id, None);
    }

    #[test]
    fn intensity_zero_at_ends() {
        assert!(strobe_intensity(0.0).abs() < 1e-6);
        assert!(strobe_intensity(STROBE_DURATION).abs() < 1e-6);
    }

    #[test]
    fn intensity_clamps_after_end() {
        assert!(strobe_intensity(STROBE_DURATION * 2.0).abs() < 1e-6);
    }

    #[test]
    fn three_peaks_reach_configured_peak() {
        for k in [1.0_f32, 3.0, 5.0] {
            let t = k / (2.0 * STROBE_PULSES) * STROBE_DURATION;
            assert!(
                (strobe_intensity(t) - STROBE_PEAK).abs() < 1e-4,
                "peak at t={t} should reach STROBE_PEAK",
            );
        }
    }

    #[test]
    fn intensity_bounded() {
        for i in 0..=120 {
            let t = i as f32 / 120.0 * STROBE_DURATION;
            let v = strobe_intensity(t);
            assert!((0.0..=STROBE_PEAK + 1e-6).contains(&v), "t={t} v={v}");
        }
    }
}
