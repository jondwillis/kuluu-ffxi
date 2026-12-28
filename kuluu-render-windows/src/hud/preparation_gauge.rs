//! Deterministic preparation state, separate from action admission, host pacing, and presentation.

use std::num::NonZeroU32;

use bevy::prelude::*;

/// Providers publish scope and ordered inputs before application; presenters read afterward.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PreparationGaugeSet {
    Publish,
    Apply,
    Present,
}

/// Installs a single state consumer without sampling time or submitting game commands.
/// Baseline presentation must select this owner explicitly when its qualified providers are available.
pub struct PreparationGaugePlugin;

impl Plugin for PreparationGaugePlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<super::interaction_lock::InteractionLockPlugin>() {
            app.add_plugins(super::interaction_lock::InteractionLockPlugin);
        }
        app.init_resource::<PreparationScope>()
            .init_resource::<PreparationGauge>()
            .init_resource::<PreparationActionIds>()
            .add_message::<PreparationGaugeInput>()
            .configure_sets(
                Update,
                (
                    PreparationGaugeSet::Publish,
                    PreparationGaugeSet::Apply,
                    PreparationGaugeSet::Present,
                )
                    .chain(),
            )
            .add_systems(Update, apply_inputs.in_set(PreparationGaugeSet::Apply))
            .add_systems(
                Update,
                publish_event_readout.in_set(PreparationGaugeSet::Present),
            );
    }
}

/// The session's Casting Time readout for event scripts. The host inserts it
/// with the session; the gauge publishes into it after each application.
#[derive(Resource, Debug, Clone, Default)]
pub struct EventCastingTimeReadout(pub ffxi_vocab::casting_time_readout::CastingTimeReadout);

/// Authoritative session generation; absence disables the consumer and clears its state.
/// Providers must use a fresh generation after reconnecting or zoning.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct PreparationScope(pub Option<u64>);

/// Shared identity allocator for local and received preparation publishers.
#[derive(Resource, Default)]
pub(crate) struct PreparationActionIds {
    scope: Option<u64>,
    last: u64,
}

impl PreparationActionIds {
    pub(crate) fn allocate(&mut self, scope: u64, minimum: u64) -> u64 {
        if self.scope != Some(scope) {
            self.scope = Some(scope);
            self.last = 0;
        }
        self.last = self
            .last
            .checked_add(1)
            .expect("preparation action identity exhausted")
            .max(minimum);
        self.last
    }
}

/// Ordered semantic input from a qualified action or game-clock provider.
#[derive(Message, Debug, Clone, Copy)]
pub struct PreparationGaugeInput {
    pub scope: u64,
    pub event: PreparationEvent,
}

#[derive(Debug, Clone, Copy)]
pub enum PreparationEvent {
    /// Action identities increase within a scope; duplicate or older starts are ignored.
    /// This positive-budget contract does not admit unqualified zero-duration actions.
    Begin { action: u64, budget: NonZeroU32 },
    /// Removes only the matching action, preserving the last calculated progress.
    End { action: u64 },
    /// Ordinals increase across actions; each callback is consumed at most once.
    /// The provider supplies the qualified factor, including its own upper bound.
    Step { ordinal: u64, factor: i32 },
}

/// Stored producer state, which can remain populated after the gauge becomes inactive.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct PreparationSample {
    pub action: Option<u64>,
    pub total: f32,
    pub remaining: f32,
    pub fraction: f32,
}

impl PreparationSample {
    /// Promotes the stored binary32 fraction before multiplication to preserve observed boundary truncation.
    pub fn percent(self) -> u32 {
        (f64::from(self.fraction) * 100.0).trunc() as u32
    }
}

/// Exclusive gauge state; only the ordered input consumer mutates its projection.
#[derive(Resource, Debug, Default)]
pub struct PreparationGauge {
    scope: Option<u64>,
    last_action: Option<u64>,
    last_ordinal: Option<u64>,
    sample: PreparationSample,
}

impl PreparationGauge {
    pub fn sample(&self) -> PreparationSample {
        self.sample
    }

    /// The open pane's remaining units, truncated, or `None` when no action
    /// holds the pane. Event opcode 0xB4 case 9 reads this value
    /// (docs/event-casting-gauge-observations.json).
    pub fn remaining_units(&self) -> Option<u32> {
        self.sample.action?;
        Some(self.sample.remaining.max(0.0).trunc() as u32)
    }

    fn reconcile_scope(&mut self, scope: Option<u64>) {
        if self.scope != scope {
            *self = Self { scope, ..default() };
        }
    }

    fn apply(&mut self, input: PreparationGaugeInput) {
        if self.scope != Some(input.scope) {
            return;
        }
        match input.event {
            PreparationEvent::Begin { action, budget } => {
                if self.last_action.is_some_and(|last| action <= last) {
                    return;
                }
                self.last_action = Some(action);
                self.sample.action = Some(action);
                self.sample.total = budget.get() as f32;
                self.sample.remaining = self.sample.total;
                // Initialization retains the previous fraction until a clock callback updates it.
            }
            PreparationEvent::End { action } => {
                if self.sample.action == Some(action) {
                    self.sample.action = None;
                }
            }
            PreparationEvent::Step { ordinal, factor } => {
                if self.last_ordinal.is_some_and(|last| ordinal <= last) {
                    return;
                }
                self.last_ordinal = Some(ordinal);
                if self.sample.action.is_none() {
                    return;
                }
                // Reaching zero remains active until the following callback or explicit removal.
                if self.sample.remaining <= 0.0 {
                    self.sample.action = None;
                    return;
                }
                self.sample.remaining = (self.sample.remaining - factor.max(1) as f32).max(0.0);
                self.sample.fraction =
                    (self.sample.total - self.sample.remaining) / self.sample.total;
            }
        }
    }
}

fn apply_inputs(
    scope: Res<PreparationScope>,
    mut inputs: MessageReader<PreparationGaugeInput>,
    mut gauge: ResMut<PreparationGauge>,
) {
    gauge.reconcile_scope(scope.0);
    for input in inputs.read() {
        gauge.apply(*input);
    }
}

fn publish_event_readout(
    gauge: Res<PreparationGauge>,
    readout: Option<Res<EventCastingTimeReadout>>,
) {
    if let Some(readout) = readout {
        readout.0.publish(gauge.remaining_units());
    }
}

#[cfg(test)]
mod tests;
