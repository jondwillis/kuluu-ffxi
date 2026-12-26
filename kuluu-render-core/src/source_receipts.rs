//! Indexed native receipt facts; admission remains a separate capability.

use crate::schedule_sets::PreparationLifecycleSet;
use crate::{
    snapshot::EventLog,
    source::SceneSource,
    spell_catalog::{OriginalSpellCatalog, OriginalSpellCatalogSet},
};
use bevy::prelude::*;
use std::marker::PhantomData;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReceiptScope {
    pub source_id: u64,
    pub generation: u64,
    pub self_id: Option<u32>,
    pub zone_id: Option<u16>,
    pub zone_generation: u64,
    pub stage_in_zone: bool,
}

impl ReceiptScope {
    pub fn same_identity(&self, other: &Self) -> bool {
        self.source_id == other.source_id
            && self.generation == other.generation
            && self.self_id == other.self_id
            && self.zone_id == other.zone_id
            && self.zone_generation == other.zone_generation
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActionReceiptFacts {
    pub scope: ReceiptScope,
    pub fold_ordinal: u64,
    pub output_ordinal: u64,
    pub context_epoch: u64,
    pub catalog_generation: u64,
    pub effect_ordinal: Option<u64>,
    pub effects: Option<[Option<u16>; 32]>,
    /// The self action state (0x037 byte `0x30`) at the fold boundary.
    pub self_action_state: Option<u8>,
}

/// Optional metadata ownership for receipt acquisition; installs no admission or gauge publisher.
pub struct SourceReceiptPlugin<S>(PhantomData<fn() -> S>);
impl<S> Default for SourceReceiptPlugin<S> {
    fn default() -> Self {
        Self(PhantomData)
    }
}

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SourceReceiptContextSet;

#[derive(Resource)]
struct SourceReceiptOwner;

impl<S> Plugin for SourceReceiptPlugin<S>
where
    S: SceneSource + Resource + Component<Mutability = bevy::ecs::component::Mutable>,
{
    fn build(&self, app: &mut App) {
        assert!(
            !app.world().contains_resource::<SourceReceiptOwner>(),
            "only one source receipt context owner may be installed"
        );
        app.insert_resource(SourceReceiptOwner)
            .init_resource::<EventLog>()
            .configure_sets(
                Update,
                SourceReceiptContextSet
                    .after(OriginalSpellCatalogSet)
                    .before(PreparationLifecycleSet),
            )
            .add_systems(Update, reconcile::<S>.in_set(SourceReceiptContextSet));
    }
}

fn reconcile<S>(
    mut source: Option<ResMut<S>>,
    catalog: Option<Res<OriginalSpellCatalog>>,
    mut events: ResMut<EventLog>,
) where
    S: SceneSource + Resource + Component<Mutability = bevy::ecs::component::Mutable>,
{
    let generation = catalog
        .as_deref()
        .filter(|catalog| catalog.catalog().is_ok())
        .map(OriginalSpellCatalog::generation);
    let context = prepare_source_context(source.as_deref_mut(), generation);
    if events.receipt_context() != context {
        events.set_receipt_context(context);
    }
}

fn prepare_source_context<S: SceneSource>(
    source: Option<&mut S>,
    generation: Option<u64>,
) -> Option<(u64, u64)> {
    let source = source?;
    source.prepare_receipt_context(generation);
    source.receipt_source_id().zip(generation)
}

#[cfg(test)]
mod tests;
