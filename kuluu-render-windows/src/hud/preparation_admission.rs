//! Preparation scope and per-receipt admission from the indexed source receipts.
//!
//! [`kuluu_render_core::source_receipts::SourceReceiptPlugin`] stamps each received action
//! with the receipt scope, and with the local status effects and action state
//! that held when it arrived. This provider turns those facts into the
//! [`PreparationScope`] and [`PreparationAdmissionSource`] that the receipt
//! publisher requires. A receipt without facts from the current scope is not
//! admitted, so the publisher ends any gauge it owns instead of guessing.
//!
//! The local actor's own receipt also needs both facts to be known, and an
//! action state outside the reference's refusing set
//! (`docs/preparation-admission-branch-observations.json`,
//! `blocked_active_state_values`). Other actors skip this test.
//!
//! A source gap ends the scope even when the receipt identity is unchanged. A
//! lagged folded stream invalidates the log and then restates the same scope
//! in one frame, so the identity alone cannot show the gap. The log's receipt
//! revision can.

use std::collections::HashMap;

use bevy::prelude::*;
use kuluu_snapshot::ViewerEvent;

use super::preparation_gauge::{PreparationGaugeSet, PreparationScope};
use super::preparation_lifecycle::{
    PreparationAdmission, PreparationAdmissionSource, PreparationLifecycleSet,
    PreparationReceiptAdmission,
};
use kuluu_render_core::snapshot::EventLog;
use kuluu_render_core::source_receipts::{
    ActionReceiptFacts, ReceiptScope, SourceReceiptContextSet,
};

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

/// The current receipt identity, the log's receipt revision, and the scope
/// number they were given.
#[derive(Resource, Default)]
struct ScopeCursor {
    current: Option<(ReceiptScope, u64)>,
    scope: u64,
    first_event: u64,
}

impl ScopeCursor {
    /// The scope number for `identity` at receipt `revision`. It advances on
    /// any identity change, so a reconnect or zone change never reuses one. It
    /// also advances on a revision change, so a source gap or a catalog
    /// change ends the scope before later receipts.
    fn enter(&mut self, identity: ReceiptScope, revision: u64, pushed_total: u64) -> u64 {
        if !self
            .current
            .is_some_and(|(current, seen)| current.same_identity(&identity) && seen == revision)
        {
            self.scope = self
                .scope
                .checked_add(1)
                .expect("preparation scope exhausted");
            self.first_event = pushed_total;
        }
        self.current = Some((identity, revision));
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

/// The action states in which the reference refuses a local actor's receipt
/// (docs/preparation-admission-branch-observations.json
/// `blocked_active_state_values`): 6, the old and the current fishing states,
/// and 51 to 53. These are action states, not status-effect ids.
const REFUSING_ACTION_STATES: [u8; 18] = {
    use ffxi_proto::decode::animation as anim;
    [
        6,
        anim::FISHING_FISH_OLD,
        anim::FISHING_CAUGHT_OLD,
        anim::FISHING_ROD_BREAK_OLD,
        anim::FISHING_LINE_BREAK_OLD,
        anim::FISHING_MONSTER_OLD,
        anim::FISHING_STOP_OLD,
        anim::FISHING_START_OLD,
        51,
        52,
        53,
        anim::FISHING_START,
        anim::FISHING_FISH,
        anim::FISHING_CAUGHT,
        anim::FISHING_ROD_BREAK,
        anim::FISHING_LINE_BREAK,
        anim::FISHING_MONSTER,
        anim::FISHING_STOP,
    ]
};

/// Whether the reference refuses a local actor's receipt in this action state.
fn action_state_refuses(state: u8) -> bool {
    REFUSING_ACTION_STATES.contains(&state)
}

/// The admission of one receipt from the current scope. Missing knowledge
/// never admits the local actor's receipt.
fn admit(local: bool, target: u32, facts: &ActionReceiptFacts) -> PreparationReceiptAdmission {
    let status_effects = if local {
        let allowed = facts
            .self_action_state
            .is_some_and(|state| !action_state_refuses(state));
        facts.effects.filter(|_| allowed)
    } else {
        Some(facts.effects.unwrap_or([None; 32]))
    };
    status_effects.map_or(PreparationReceiptAdmission::Rejected, |status_effects| {
        PreparationReceiptAdmission::Admitted {
            target,
            status_effects,
        }
    })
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
    let number = cursor.enter(identity, events.receipt_revision(), events.pushed_total);
    if scope.0 != Some(number) {
        scope.0 = Some(number);
    }
    let receipts = events
        .recent_with_index()
        .filter(|(index, _)| *index >= cursor.first_event)
        .filter_map(|(index, event)| {
            let ViewerEvent::ActionStarted {
                actor_id,
                target_id: Some(target),
                ..
            } = event
            else {
                return None;
            };
            let facts = events.action_receipt(index)?;
            let witness = if facts.scope.same_identity(&identity) {
                admit(*actor_id == actor, *target, facts)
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
    use kuluu_render_core::source::SourceEventUpdate;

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
        assert_eq!(cursor.enter(identity(1), 0, 10), 1);
        assert_eq!(cursor.enter(identity(1), 0, 14), 1);
        assert_eq!(cursor.first_event, 10);
        assert_eq!(cursor.enter(identity(2), 0, 20), 2);
        assert_eq!(cursor.first_event, 20);
    }

    #[test]
    fn a_receipt_revision_change_ends_the_scope_under_the_same_identity() {
        let mut cursor = ScopeCursor::default();
        assert_eq!(cursor.enter(identity(1), 3, 10), 1);
        assert_eq!(cursor.enter(identity(1), 4, 16), 2);
        assert_eq!(cursor.first_event, 16);
        assert_eq!(cursor.enter(identity(1), 4, 18), 2);
        assert_eq!(cursor.first_event, 16);
    }

    /// A lagged stream invalidates and restates the same scope in one frame.
    /// The admission still moves to a new scope that starts after the gap.
    #[test]
    fn a_same_frame_source_gap_moves_admission_to_a_new_scope() {
        let mut app = App::new();
        app.add_plugins(PreparationAdmissionPlugin);
        let mut log = EventLog::default();
        log.set_receipt_context(Some((1, 1)));
        log.admit_source_updates(vec![SourceEventUpdate::Scope(identity(1))]);
        app.insert_resource(log);
        app.update();
        let before = app
            .world()
            .resource::<PreparationAdmissionSource>()
            .0
            .clone();
        let before = before.expect("an in-zone scope admits");

        let mut log = app.world_mut().resource_mut::<EventLog>();
        log.admit_source_updates(vec![
            SourceEventUpdate::Invalidate,
            SourceEventUpdate::Scope(identity(1)),
        ]);
        app.update();
        let after = app
            .world()
            .resource::<PreparationAdmissionSource>()
            .0
            .clone();
        let after = after.expect("the restated scope admits");
        assert_ne!(after.scope, before.scope);
        assert_eq!(
            app.world().resource::<PreparationScope>().0,
            Some(after.scope)
        );
    }

    fn facts(
        effects: Option<[Option<u16>; 32]>,
        self_action_state: Option<u8>,
    ) -> ActionReceiptFacts {
        ActionReceiptFacts {
            scope: identity(1),
            fold_ordinal: 1,
            output_ordinal: 1,
            context_epoch: 1,
            catalog_generation: 1,
            effect_ordinal: None,
            effects,
            self_action_state,
        }
    }

    fn admitted(local: bool, facts: &ActionReceiptFacts) -> bool {
        matches!(
            admit(local, 28, facts),
            PreparationReceiptAdmission::Admitted { .. }
        )
    }

    #[test]
    fn the_local_actor_is_refused_in_each_listed_action_state() {
        let refused = [
            6, 38, 39, 40, 41, 42, 43, 50, 51, 52, 53, 56, 57, 58, 59, 60, 61, 62,
        ];
        for state in 0..=u8::MAX {
            let receipt = facts(Some([None; 32]), Some(state));
            assert_eq!(
                admitted(true, &receipt),
                !refused.contains(&state),
                "state {state}"
            );
            assert!(admitted(false, &receipt), "other actor, state {state}");
        }
    }

    #[test]
    fn an_unknown_fact_never_admits_the_local_actor() {
        for receipt in [facts(Some([None; 32]), None), facts(None, Some(0))] {
            assert!(!admitted(true, &receipt));
            assert!(admitted(false, &receipt));
        }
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
