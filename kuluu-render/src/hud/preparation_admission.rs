//! Preparation scope and per-receipt admission from the indexed source receipts.
//!
//! [`crate::source_receipts::SourceReceiptPlugin`] stamps each received action
//! with the receipt scope and the local status effects that held when it
//! arrived. This provider turns those facts into the
//! [`PreparationScope`] and [`PreparationAdmissionSource`] that the receipt
//! publisher requires. A receipt without facts from the current scope is not
//! admitted, so the publisher ends any gauge it owns instead of guessing.

use std::collections::HashMap;

use bevy::prelude::*;
use kuluu_snapshot::ViewerEvent;

use super::preparation_gauge::{PreparationGaugeSet, PreparationScope};
use super::preparation_lifecycle::{
    PreparationAdmission, PreparationAdmissionSource, PreparationLifecycleSet,
    PreparationReceiptAdmission,
};
use crate::snapshot::EventLog;
use crate::source_receipts::{ReceiptScope, SourceReceiptContextSet};

/// Publishes scope and admission before the receipt publisher reads them.
pub struct PreparationAdmissionPlugin;

/// Scope and admission publication.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PreparationAdmissionSet;

impl Plugin for PreparationAdmissionPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PreparationScope>()
            .init_resource::<PreparationAdmissionSource>()
            .init_resource::<ScopeCursor>()
            .configure_sets(
                Update,
                PreparationAdmissionSet
                    .after(SourceReceiptContextSet)
                    .before(PreparationLifecycleSet)
                    .in_set(PreparationGaugeSet::Publish),
            )
            .add_systems(Update, publish.in_set(PreparationAdmissionSet));
    }
}

/// The current receipt identity and the scope number it was given.
#[derive(Resource, Default)]
struct ScopeCursor {
    current: Option<ReceiptScope>,
    scope: u64,
    first_event: u64,
}

impl ScopeCursor {
    /// The scope number for `identity`, advancing on any identity change so
    /// a reconnect or zone change never reuses one.
    fn enter(&mut self, identity: ReceiptScope, pushed_total: u64) -> u64 {
        if !self
            .current
            .is_some_and(|current| current.same_identity(&identity))
        {
            self.scope = self
                .scope
                .checked_add(1)
                .expect("preparation scope exhausted");
            self.first_event = pushed_total;
        }
        self.current = Some(identity);
        self.scope
    }
}

/// The local actor of an in-zone receipt scope.
fn local_actor(identity: &ReceiptScope) -> Option<u32> {
    identity
        .stage_in_zone
        .then_some(identity.self_id)
        .flatten()
        .filter(|id| *id != 0)
}

fn publish(
    events: Option<Res<EventLog>>,
    mut cursor: ResMut<ScopeCursor>,
    mut scope: ResMut<PreparationScope>,
    mut admission: ResMut<PreparationAdmissionSource>,
) {
    // Without a receipt log this provider owns nothing and leaves the scope alone.
    let Some(events) = events else {
        return;
    };
    let identity = events.receipt_scope();
    let (Some(identity), Some(actor)) = (identity, identity.as_ref().and_then(local_actor)) else {
        cursor.current = None;
        if scope.0.is_some() {
            scope.0 = None;
        }
        if admission.0.is_some() {
            admission.0 = None;
        }
        return;
    };
    let number = cursor.enter(identity, events.pushed_total);
    if scope.0 != Some(number) {
        scope.0 = Some(number);
    }
    let receipts = events
        .recent_with_index()
        .filter(|(index, _)| *index >= cursor.first_event)
        .filter_map(|(index, event)| {
            let ViewerEvent::ActionStarted {
                target_id: Some(target),
                ..
            } = event
            else {
                return None;
            };
            let facts = events.action_receipt(index)?;
            let witness = if facts.scope.same_identity(&identity) {
                PreparationReceiptAdmission::Admitted {
                    target: *target,
                    status_effects: facts.effects.unwrap_or([None; 32]),
                }
            } else {
                PreparationReceiptAdmission::Rejected
            };
            Some((index, witness))
        })
        .collect::<HashMap<_, _>>();
    admission.0 = Some(PreparationAdmission {
        scope: number,
        local_actor: actor,
        first_event: cursor.first_event,
        receipts,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn identity(zone_generation: u64) -> ReceiptScope {
        ReceiptScope {
            source_id: 1,
            generation: 1,
            self_id: Some(28),
            zone_id: Some(230),
            zone_generation,
            stage_in_zone: true,
        }
    }

    #[test]
    fn a_new_zone_generation_starts_a_new_scope_from_the_current_event() {
        let mut cursor = ScopeCursor::default();
        assert_eq!(cursor.enter(identity(1), 10), 1);
        assert_eq!(cursor.enter(identity(1), 14), 1);
        assert_eq!(cursor.first_event, 10);
        assert_eq!(cursor.enter(identity(2), 20), 2);
        assert_eq!(cursor.first_event, 20);
    }

    #[test]
    fn only_an_in_zone_scope_with_a_local_actor_admits() {
        assert_eq!(local_actor(&identity(1)), Some(28));
        let staging = ReceiptScope {
            stage_in_zone: false,
            ..identity(1)
        };
        assert_eq!(local_actor(&staging), None);
        let nobody = ReceiptScope {
            self_id: None,
            ..identity(1)
        };
        assert_eq!(local_actor(&nobody), None);
    }
}
