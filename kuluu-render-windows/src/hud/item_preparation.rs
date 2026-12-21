//! Local item preparation publication, separate from submission and authoritative outcomes.

use std::{num::NonZeroU32, sync::Arc};

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use ffxi_dat::DatRoot;

use super::item_dat_root::{ItemDatRoot, ItemIconCache};
use super::preparation_gauge::{
    PreparationActionIds, PreparationEvent, PreparationGauge, PreparationGaugeInput,
    PreparationGaugeSet, PreparationScope,
};
use super::preparation_lifecycle::PreparationLifecycleSet;

/// The provider must qualify the held item, intended target, route, and current session before publication.
/// A submission attempt alone does not establish those facts or server acceptance.
#[derive(Message, Clone, Copy, Debug)]
pub struct LocalItemPreparationInput {
    pub scope: u64,
    /// Strictly increasing request ordinal within the current session scope.
    pub ordinal: u64,
    pub item_no: u16,
    pub target_id: u32,
}

/// Publishes local starts without installing item admission, metadata, clocks, or a presentation owner.
pub struct LocalItemPreparationPlugin;

impl Plugin for LocalItemPreparationPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Cursor>()
            .init_resource::<PreparationActionIds>()
            .add_message::<LocalItemPreparationInput>()
            .add_message::<PreparationGaugeInput>()
            .add_systems(
                Update,
                publish
                    .in_set(PreparationGaugeSet::Publish)
                    .after(PreparationLifecycleSet),
            );
    }
}

#[derive(Resource, Default)]
struct Cursor {
    scope: Option<u64>,
    last_request: Option<u64>,
    source: Option<Arc<DatRoot>>,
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

#[derive(SystemParam)]
struct Providers<'w> {
    scope: Option<Res<'w, PreparationScope>>,
    root: Option<Res<'w, ItemDatRoot>>,
    cache: Option<ResMut<'w, ItemIconCache>>,
    gauge: Option<Res<'w, PreparationGauge>>,
}

fn publish(
    mut providers: Providers,
    mut cursor: ResMut<Cursor>,
    mut identities: ResMut<PreparationActionIds>,
    mut requests: MessageReader<LocalItemPreparationInput>,
    mut inputs: MessageWriter<PreparationGaugeInput>,
) {
    let scope = providers.scope.as_ref().and_then(|scope| scope.0);
    if cursor.scope != scope {
        cursor.release(&mut inputs);
        cursor.scope = scope;
        cursor.last_request = None;
    }
    let source = providers.root.as_ref().and_then(|root| root.0.clone());
    let unchanged = match (&cursor.source, &source) {
        (Some(a), Some(b)) => Arc::ptr_eq(a, b),
        (None, None) => true,
        _ => false,
    };
    if !unchanged || providers.cache.is_none() || providers.gauge.is_none() {
        cursor.release(&mut inputs);
    }
    cursor.source = source;
    let table = providers
        .root
        .as_deref()
        .zip(providers.cache.as_deref_mut())
        .and_then(|(root, cache)| cache.table(root));
    for request in requests.read() {
        if scope != Some(request.scope)
            || cursor
                .last_request
                .is_some_and(|last| request.ordinal <= last)
        {
            continue;
        }
        cursor.last_request = Some(request.ordinal);
        if request.target_id == 0 || providers.gauge.is_none() {
            continue;
        }
        let budget = table
            .as_ref()
            .and_then(|table| table.lookup(request.item_no))
            .and_then(|item| item.preparation_scalar)
            .and_then(|scalar| NonZeroU32::new(u32::from(scalar) * 20));
        let Some(budget) = budget else {
            continue;
        };
        let action = identities.allocate(request.scope, 1);
        inputs.write(PreparationGaugeInput {
            scope: request.scope,
            event: PreparationEvent::Begin { action, budget },
        });
        cursor.owned_action = Some((request.scope, action));
    }
}

#[cfg(test)]
mod tests;
