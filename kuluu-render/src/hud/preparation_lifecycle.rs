//! Publishes preparation inputs from received actions and explicitly admitted source facts.

use std::collections::HashMap;
use std::num::NonZeroU32;

use bevy::prelude::*;
use ffxi_dat::spell_catalog::SpellId;
use kuluu_snapshot::ViewerEvent;

use super::preparation_gauge::{
    PreparationEvent, PreparationGauge, PreparationGaugeInput, PreparationGaugeSet,
    PreparationScope,
};
use crate::snapshot::EventLog;
use crate::spell_catalog::{OriginalSpellCatalog, OriginalSpellCatalogSet};

/// A provider qualifies actor/target admission and status freshness at the receipt boundary.
/// The renderer must not infer this witness from an independently sampled latest snapshot.
#[derive(Debug, Clone)]
pub struct PreparationAdmission {
    pub scope: u64,
    pub local_actor: u32,
    /// First eligible EventLog index, stamped when this admission scope becomes valid.
    pub first_event: u64,
    /// Exact event-index witnesses; providers retain only the current EventLog window.
    pub receipts: HashMap<u64, PreparationReceiptAdmission>,
}

/// Admission and status facts belong to one received action, without applying later status to earlier receipts.
#[derive(Debug, Clone)]
pub enum PreparationReceiptAdmission {
    Rejected,
    Admitted {
        target: u32,
        status_effects: [Option<u16>; 32],
    },
}

/// Absence disables publication and removes only this publisher's active projection.
#[derive(Resource, Default)]
pub struct PreparationAdmissionSource(pub Option<PreparationAdmission>);

/// Optional receipt publisher; installs neither admission, metadata, clock nor presentation providers.
pub struct PreparationLifecyclePlugin;

/// Receipt publication precedes same-frame clock callbacks and gauge application.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PreparationLifecycleSet;

impl Plugin for PreparationLifecyclePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PreparationAdmissionSource>()
            .init_resource::<Cursor>()
            .add_message::<PreparationGaugeInput>()
            .add_systems(
                Update,
                publish
                    .after(OriginalSpellCatalogSet)
                    .in_set(PreparationLifecycleSet)
                    .in_set(PreparationGaugeSet::Publish),
            );
    }
}

#[derive(Resource, Default)]
struct Cursor {
    key: Option<(u64, u32, u64)>,
    catalog_generation: Option<u64>,
    next_event: u64,
    owned_action: Option<(u64, u64)>,
}

impl Cursor {
    fn release(&mut self, inputs: &mut MessageWriter<PreparationGaugeInput>) {
        if let Some((scope, action)) = self.owned_action.take() {
            inputs.write(PreparationGaugeInput {
                scope,
                event: PreparationEvent::End { action },
            });
        }
    }
}

fn publish(
    admission: Res<PreparationAdmissionSource>,
    scope: Option<Res<PreparationScope>>,
    events: Option<Res<EventLog>>,
    catalog: Option<Res<OriginalSpellCatalog>>,
    gauge: Option<Res<PreparationGauge>>,
    mut cursor: ResMut<Cursor>,
    mut inputs: MessageWriter<PreparationGaugeInput>,
) {
    let qualified = admission.0.as_ref().filter(|witness| {
        witness.local_actor != 0 && scope.as_ref().and_then(|scope| scope.0) == Some(witness.scope)
    });
    let providers = qualified.zip(events.as_deref()).zip(catalog.as_deref());
    let Some(((admission, events), catalog)) = providers.filter(|((_, events), catalog)| {
        catalog.catalog().is_ok() && events.pushed_total >= cursor.next_event
    }) else {
        cursor.release(&mut inputs);
        cursor.key = None;
        cursor.catalog_generation = None;
        if let Some(events) = events {
            cursor.next_event = events.pushed_total;
        }
        return;
    };

    let key = (
        admission.scope,
        admission.local_actor,
        admission.first_event,
    );
    if cursor.key != Some(key) {
        cursor.release(&mut inputs);
        cursor.key = Some(key);
        cursor.next_event = cursor.next_event.max(admission.first_event);
    }
    if cursor
        .catalog_generation
        .is_some_and(|previous| previous != catalog.generation())
    {
        cursor.release(&mut inputs);
        cursor.next_event = events.pushed_total;
    }
    cursor.catalog_generation = Some(catalog.generation());
    let first_available = events
        .pushed_total
        .saturating_sub(events.recent.len() as u64);
    if cursor.next_event < first_available {
        // Missing edges can include a terminal event. Do not reconstruct an active cast from a partial batch.
        cursor.release(&mut inputs);
        cursor.next_event = events.pushed_total;
        return;
    }

    let mut current_action = gauge.as_ref().and_then(|gauge| gauge.sample().action);
    for (ordinal, event) in events.recent_with_index() {
        if ordinal < cursor.next_event {
            continue;
        }
        let ViewerEvent::ActionStarted {
            actor_id,
            action_kind: 8,
            action_id,
            target_id: Some(target),
            first_value: Some(value),
            ..
        } = event
        else {
            continue;
        };
        if *actor_id != admission.local_actor {
            continue;
        }
        let Some(witness) = admission.receipts.get(&ordinal) else {
            if cursor
                .owned_action
                .is_some_and(|(_, action)| Some(action) == current_action)
            {
                current_action = None;
            }
            cursor.release(&mut inputs);
            continue;
        };
        let PreparationReceiptAdmission::Admitted {
            target: admitted_target,
            status_effects,
        } = witness
        else {
            continue;
        };
        if *target == 0 || target != admitted_target {
            continue;
        }
        if action_id.to_le_bytes()[..2] != *b"ca" {
            // The original end helper ignores the incoming spell identity and removes the current shared pane.
            if let Some(action) = current_action.take() {
                inputs.write(PreparationGaugeInput {
                    scope: admission.scope,
                    event: PreparationEvent::End { action },
                });
            }
            cursor.owned_action = None;
            continue;
        }
        if status_effects.contains(&Some(48)) {
            continue;
        }
        let Some(budget) = catalog
            .catalog()
            .ok()
            .and_then(|catalog| catalog.metadata(SpellId(*value as u16)).ok())
            .and_then(|spell| NonZeroU32::new(u32::from(spell.preparation_scalar) * 20))
        else {
            continue;
        };
        let action = ordinal
            .checked_add(1)
            .expect("preparation action ordinal exhausted");
        inputs.write(PreparationGaugeInput {
            scope: admission.scope,
            event: PreparationEvent::Begin { action, budget },
        });
        current_action = Some(action);
        cursor.owned_action = Some((admission.scope, action));
    }
    cursor.next_event = events.pushed_total;
}

#[cfg(test)]
mod tests;
