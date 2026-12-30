//! Admitted battle UI updates own pulse state independently from paint readiness.

use bevy::prelude::*;

use super::combat_vitals::{CombatTp, TpPulse};

/// `admitted` is the open state of the panel. A missing `available_tp` leaves the panel open.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct CombatVitalsUpdateInput {
    pub available_tp: Option<CombatTp>,
    pub admitted: bool,
}

/// Paint consumes this state without advancing the controller.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq)]
pub struct CombatVitalsPulseFrame {
    pub alpha: u8,
    /// Includes admitted invocations that return because the provider is absent.
    pub admitted_updates: u64,
    /// Counts arithmetic-owner calls, including low-TP updates that preserve phase.
    pub provider_updates: u64,
}

impl Default for CombatVitalsPulseFrame {
    fn default() -> Self {
        Self {
            alpha: 128,
            admitted_updates: 0,
            provider_updates: 0,
        }
    }
}

#[derive(Resource, Default)]
struct Controller(TpPulse);

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CombatVitalsPulseDriverSet;

pub struct CombatVitalsPulseDriverPlugin;

impl Plugin for CombatVitalsPulseDriverPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Controller>()
            .init_resource::<CombatVitalsPulseFrame>()
            .add_systems(Update, advance.in_set(CombatVitalsPulseDriverSet));
    }
}

fn advance(
    input: Option<Res<CombatVitalsUpdateInput>>,
    mut was_open: Local<bool>,
    mut controller: ResMut<Controller>,
    mut frame: ResMut<CombatVitalsPulseFrame>,
) {
    let admitted = input.filter(|input| input.admitted);
    let opening = admitted.is_some() && !*was_open;
    *was_open = admitted.is_some();
    let Some(input) = admitted else {
        return;
    };
    // Each opening of the panel starts over: docs/charts/combat-self-gauge-tp-pulse.md#self-gauge-tp-pulse
    if opening {
        controller.0 = TpPulse::default();
        frame.alpha = CombatVitalsPulseFrame::default().alpha;
    }
    frame.admitted_updates = frame
        .admitted_updates
        .checked_add(1)
        .expect("combat UI admission counter exhausted");
    let Some(tp) = input.available_tp else {
        return;
    };
    let state = controller.0.update(tp);
    frame.alpha = state.map_or(128, |state| state.alpha());
    frame.provider_updates = frame
        .provider_updates
        .checked_add(1)
        .expect("combat UI provider-update counter exhausted");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(app: &mut App, tp: Option<u32>, admitted: bool) {
        app.insert_resource(CombatVitalsUpdateInput {
            available_tp: tp.map(CombatTp::new),
            admitted,
        });
    }

    #[test]
    fn each_admission_steps_once_without_paint_art_gpu_or_elapsed_time() {
        let mut app = App::new();
        app.add_plugins(CombatVitalsPulseDriverPlugin);
        input(&mut app, Some(1000), true);
        let mut expected = TpPulse::default();
        for count in 1..=24 {
            let alpha = expected.update(CombatTp::new(1000)).unwrap().alpha();
            app.update();
            assert_eq!(
                *app.world().resource::<CombatVitalsPulseFrame>(),
                CombatVitalsPulseFrame {
                    alpha,
                    admitted_updates: count,
                    provider_updates: count,
                }
            );
            assert_eq!(app.world().resource::<Controller>().0, expected);
        }
    }

    #[test]
    fn provider_absence_in_an_open_panel_preserves_phase_and_remembered_tp() {
        let mut app = App::new();
        app.add_plugins(CombatVitalsPulseDriverPlugin);
        input(&mut app, Some(1000), true);
        app.update();
        app.update();
        let before = app.world().resource::<Controller>().0.clone();
        let mut frame = *app.world().resource::<CombatVitalsPulseFrame>();
        input(&mut app, None, true);
        app.update();
        frame.admitted_updates += 1;
        assert_eq!(app.world().resource::<Controller>().0, before);
        assert_eq!(*app.world().resource::<CombatVitalsPulseFrame>(), frame);
        input(&mut app, Some(2000), true);
        app.update();
        let mut expected = before;
        expected.update(CombatTp::new(2000));
        assert_eq!(app.world().resource::<Controller>().0, expected);
    }

    #[test]
    fn reopening_the_panel_restarts_the_pulse_at_its_first_level() {
        let mut app = App::new();
        app.add_plugins(CombatVitalsPulseDriverPlugin);
        input(&mut app, Some(1000), true);
        for _ in 0..3 {
            app.update();
        }
        let closed_phase = app.world().resource::<Controller>().0.clone();
        input(&mut app, Some(1000), false);
        app.update();
        assert_eq!(app.world().resource::<Controller>().0, closed_phase);
        input(&mut app, Some(1000), true);
        app.update();
        let mut expected = TpPulse::default();
        let first = expected.update(CombatTp::new(1000)).unwrap();
        assert_eq!(app.world().resource::<Controller>().0, expected);
        assert_eq!(
            app.world().resource::<CombatVitalsPulseFrame>().alpha,
            first.alpha()
        );
    }

    #[test]
    fn admitted_low_tp_updates_remembered_threshold_without_resetting_phase() {
        let mut app = App::new();
        app.add_plugins(CombatVitalsPulseDriverPlugin);
        input(&mut app, Some(1000), true);
        app.update();
        app.update();
        let phase = app.world().resource::<Controller>().0.state();
        input(&mut app, Some(0), true);
        app.update();
        assert_eq!(app.world().resource::<Controller>().0.state(), phase);
        input(&mut app, Some(1000), true);
        app.update();
        assert_eq!(
            app.world().resource::<Controller>().0.state(),
            TpPulse::default().update(CombatTp::new(1000))
        );
    }

    #[test]
    fn omission_installs_no_controller_or_paint_state() {
        let mut app = App::new();
        input(&mut app, Some(1000), true);
        app.update();
        assert!(!app.world().contains_resource::<Controller>());
        assert!(!app.world().contains_resource::<CombatVitalsPulseFrame>());
    }
}
