//! One serial map-session owner for received recasts and separate provisional send throttling.

use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use ffxi_dat::spell_catalog::{OriginalSpellCatalog, SpellCatalogError, SpellId};
use ffxi_dat::spell_info::SpellStatic;
use kuluu_snapshot::{
    SpellRecastBasis, SpellRecastEntry, SpellRecastSnapshot, SpellRecastSource, SpellRecastState,
    SpellRecastUnavailable, SpellRecastUpdate,
};

use crate::event_bus::EventSender;
use crate::state::AgentEvent;

/// First spell id of the Trust summons.
const TRUST_SPELL_ID_MIN: u16 = 896;

static NEXT_EPOCH: AtomicU64 = AtomicU64::new(1);

fn next_epoch() -> u64 {
    NEXT_EPOCH
        .try_update(Ordering::Relaxed, Ordering::Relaxed, |value| {
            value.checked_add(1)
        })
        .expect("spell recast epoch exhausted")
}

#[derive(Clone)]
pub(super) enum SpellMetadata {
    Missing,
    Rejected(Arc<SpellCatalogError>),
    Qualified(Arc<OriginalSpellCatalog>),
    #[cfg(test)]
    Synthetic(BTreeMap<u16, SpellStatic>),
}

impl SpellMetadata {
    pub(super) fn open(root: &ffxi_dat::DatRoot) -> Self {
        let metadata = match OriginalSpellCatalog::open(root) {
            Ok(catalog) => Self::Qualified(Arc::new(catalog)),
            Err(error) => Self::Rejected(Arc::new(error)),
        };
        if let Self::Rejected(error) = &metadata {
            tracing::warn!(%error, "qualified spell recast metadata unavailable");
        }
        metadata
    }

    fn source(&self) -> SpellRecastSource {
        match self {
            Self::Missing => SpellRecastSource::MissingSource,
            Self::Rejected(_) => SpellRecastSource::RejectedSource,
            Self::Qualified(_) => SpellRecastSource::QualifiedOriginalCatalog,
            #[cfg(test)]
            Self::Synthetic(_) => SpellRecastSource::QualifiedOriginalCatalog,
        }
    }

    fn get(&self, id: u16) -> Option<SpellStatic> {
        match self {
            Self::Qualified(catalog) => catalog.metadata(SpellId(id)).ok().copied(),
            #[cfg(test)]
            Self::Synthetic(entries) => entries.get(&id).copied(),
            _ => None,
        }
    }
}

#[derive(Clone, Copy)]
enum Counter {
    Received {
        started: Instant,
        ticks: u16,
        basis: SpellRecastBasis,
    },
    Unavailable(SpellRecastUnavailable),
}

impl Counter {
    fn state(self, now: Instant) -> SpellRecastState {
        match self {
            Self::Unavailable(reason) => SpellRecastState::Unavailable(reason),
            Self::Received {
                started,
                ticks,
                basis,
            } => {
                let elapsed = now.checked_duration_since(started).unwrap_or_default();
                let elapsed_ticks = elapsed.as_nanos().saturating_mul(60) / 1_000_000_000;
                let remaining = u128::from(ticks).saturating_sub(elapsed_ticks);
                SpellRecastState::Received {
                    next_seconds: remaining.div_ceil(60) as u16,
                    basis,
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SendBlock {
    ReceivedRecast,
    ProvisionalThrottle,
}

pub(super) struct ReceivedSpellRecasts {
    actor_id: u32,
    zone_id: Option<u16>,
    metadata: SpellMetadata,
    effects: Option<[Option<u16>; 32]>,
    counters: BTreeMap<u16, Counter>,
    provisional: HashMap<u16, Instant>,
    epoch: u64,
    revision: u64,
    last: Option<SpellRecastSnapshot>,
    replacement: bool,
    events: EventSender,
}

impl ReceivedSpellRecasts {
    pub(super) fn new(actor_id: u32, metadata: SpellMetadata, events: EventSender) -> Self {
        Self {
            actor_id,
            zone_id: None,
            metadata,
            effects: None,
            counters: BTreeMap::new(),
            provisional: HashMap::new(),
            epoch: next_epoch(),
            revision: 0,
            last: None,
            replacement: false,
            events,
        }
    }

    /// Matching LOGIN starts a native zone scope. This reset is not original lifecycle evidence.
    pub(super) fn login(&mut self, actor_id: u32, zone_id: u16, now: Instant) {
        if actor_id == 0 || actor_id != self.actor_id {
            return;
        }
        self.reset();
        if zone_id != 0 {
            self.zone_id = Some(zone_id);
        }
        self.publish(now);
    }

    fn reset(&mut self) {
        self.epoch = next_epoch();
        self.revision = 0;
        self.zone_id = None;
        self.effects = None;
        self.counters.clear();
        self.provisional.clear();
        self.last = None;
        self.replacement = true;
    }

    pub(super) fn invalidate(&mut self, now: Instant) {
        self.reset();
        self.publish(now);
    }

    /// Called in the same ordered handler as the genuine effect receipt, before later packets.
    pub(super) fn effects(&mut self, actor_id: u32, effects: [Option<u16>; 32]) {
        if self.zone_id.is_some() && actor_id != 0 && actor_id == self.actor_id {
            self.effects = Some(effects);
        }
    }

    pub(super) fn finish(
        &mut self,
        actor_id: u32,
        action_kind: u8,
        spell_id: u32,
        info: Option<u32>,
        now: Instant,
    ) {
        if self.zone_id.is_none() || actor_id == 0 || actor_id != self.actor_id || action_kind != 4
        {
            return;
        }
        let Ok(id) = u16::try_from(spell_id) else {
            return;
        };
        if !(1..=1023).contains(&id) {
            return;
        }
        // Observed on the reference: a Trust summon repeated 18 s after the first
        // reaches the server, so the summon's recast is not a local send block.
        if id >= TRUST_SPELL_ID_MIN {
            self.provisional.remove(&id);
            return;
        }
        match self.duration(id, info) {
            Ok((ticks, basis)) => {
                self.counters.insert(
                    id,
                    Counter::Received {
                        started: now,
                        ticks,
                        basis,
                    },
                );
                self.provisional.remove(&id);
                self.replacement = true;
            }
            Err(reason) => {
                self.counters.insert(id, Counter::Unavailable(reason));
            }
        }
        self.publish(now);
    }

    fn duration(
        &self,
        id: u16,
        info: Option<u32>,
    ) -> Result<(u16, SpellRecastBasis), SpellRecastUnavailable> {
        let info = info.ok_or(SpellRecastUnavailable::MissingDuration)?;
        let metadata = self
            .metadata
            .get(id)
            .ok_or(SpellRecastUnavailable::MissingMetadata)?;
        let effects = self.effects.ok_or(SpellRecastUnavailable::MissingEffects)?;
        let seconds = info as u16;
        let ticks = if seconds == 0 {
            u64::from(metadata.recast_ms) * 60 / 1000
        } else {
            u64::from(seconds) * 60
        };
        if seconds > i16::MAX as u16 || ticks > i16::MAX as u64 {
            return Err(SpellRecastUnavailable::UnsupportedDuration);
        }
        if effects
            .iter()
            .flatten()
            .any(|effect| matches!(effect, 48 | 230))
        {
            return Ok((0, SpellRecastBasis::EffectOverride));
        }
        Ok((
            ticks as u16,
            if seconds == 0 {
                SpellRecastBasis::MetadataFallback
            } else {
                SpellRecastBasis::ReceivedDuration
            },
        ))
    }

    pub(super) fn outgoing(&mut self, spell_id: u16, milliseconds: u32, now: Instant) {
        if milliseconds > 0 {
            self.provisional.insert(
                spell_id,
                now + Duration::from_millis(u64::from(milliseconds)),
            );
        }
    }

    /// The outgoing throttle lives only while a cast is in flight. A refused or
    /// interrupted cast sends no finish receipt, so without this it would hold
    /// the spell for its whole base recast (240 s for a Trust).
    pub(super) fn settle_outgoing(&mut self, cast_in_flight: bool) {
        if !cast_in_flight {
            self.provisional.clear();
        }
    }

    pub(super) fn blocks_send(&mut self, spell_id: u16, now: Instant) -> Option<SendBlock> {
        self.publish(now);
        if self.counters.get(&spell_id).is_some_and(|counter| {
            matches!(counter.state(now), SpellRecastState::Received { next_seconds, .. } if next_seconds > 0)
        }) {
            return Some(SendBlock::ReceivedRecast);
        }
        self.provisional
            .get(&spell_id)
            .filter(|until| now < **until)
            .map(|_| SendBlock::ProvisionalThrottle)
    }

    /// The existing 100ms session tick publishes only changed integer/source states, not clock samples.
    pub(super) fn publish(&mut self, now: Instant) {
        let projection = self.zone_id.map(|zone_id| SpellRecastSnapshot {
            actor_id: self.actor_id,
            zone_id,
            epoch: self.epoch,
            revision: self.revision,
            source: self.metadata.source(),
            entries: self
                .counters
                .iter()
                .map(|(&spell_id, &counter)| SpellRecastEntry {
                    spell_id,
                    state: counter.state(now),
                })
                .collect(),
        });
        if !self.replacement && self.last == projection {
            return;
        }
        self.revision = self
            .revision
            .checked_add(1)
            .expect("spell recast revision exhausted");
        let projection = projection.map(|mut value| {
            value.revision = self.revision;
            value
        });
        self.last = projection.clone();
        self.replacement = false;
        let _ = self.events.send(AgentEvent::SpellRecastsUpdated {
            update: SpellRecastUpdate {
                actor_id: self.actor_id,
                epoch: self.epoch,
                revision: self.revision,
                projection,
            },
        });
    }
}

impl Drop for ReceivedSpellRecasts {
    fn drop(&mut self) {
        if self.zone_id.is_some() {
            self.invalidate(Instant::now());
        }
    }
}

#[cfg(test)]
pub(super) fn synthetic_metadata(recast_ms: u32) -> SpellMetadata {
    let record = SpellStatic {
        magic_type: ffxi_dat::spell_info::MagicType::WhiteMagic,
        base_mp_cost: 8,
        cost_restriction_flags: 1,
        required_levels_by_job: [0; 24],
        job_permission_mask: 0,
        raw_target_specification: 0,
        sort_rank: 0,
        primary_icon_selector: 0,
        alternate_icon_selector: 0,
        preparation_scalar: 8,
        area_radius_code: 0,
        area_shape: 0,
        range_code: 0,
        cast_time_ms: 2000,
        recast_ms,
    };
    SpellMetadata::Synthetic((1..=1023).map(|id| (id, record)).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_owner(
        metadata: SpellMetadata,
        now: Instant,
    ) -> (ReceivedSpellRecasts, crate::event_bus::FoldReceiver) {
        let (events, _) = EventSender::channel(1);
        let receiver = events.subscribe_fold();
        let mut owner = ReceivedSpellRecasts::new(7, metadata, events);
        owner.login(7, 100, now);
        (owner, receiver)
    }

    fn state(owner: &ReceivedSpellRecasts) -> SpellRecastState {
        owner.last.as_ref().unwrap().state(1)
    }

    fn drain(receiver: &mut crate::event_bus::FoldReceiver) -> Vec<SpellRecastUpdate> {
        let mut updates = Vec::new();
        while let Ok(event) = receiver.try_recv() {
            if let AgentEvent::SpellRecastsUpdated { update } = event {
                updates.push(update);
            }
        }
        updates
    }

    #[test]
    fn a_trust_summon_finish_leaves_no_local_recast_block() {
        let now = Instant::now();
        let (mut owner, _updates) = make_owner(synthetic_metadata(240_000), now);
        owner.effects(7, [None; 32]);
        owner.outgoing(896, 240_000, now);
        owner.finish(7, 4, 896, Some(0), now);
        assert_eq!(owner.blocks_send(896, now + Duration::from_secs(18)), None);
        owner.finish(7, 4, 1, Some(0), now);
        assert!(owner.blocks_send(1, now + Duration::from_secs(1)).is_some());
    }

    #[test]
    fn outgoing_throttle_ends_with_the_cast() {
        let now = Instant::now();
        let (mut owner, _updates) = make_owner(synthetic_metadata(240_000), now);
        owner.outgoing(1, 240_000, now);
        owner.settle_outgoing(true);
        assert_eq!(
            owner.blocks_send(1, now + Duration::from_secs(1)),
            Some(SendBlock::ProvisionalThrottle)
        );
        owner.settle_outgoing(false);
        assert_eq!(owner.blocks_send(1, now + Duration::from_secs(17)), None);
    }

    #[test]
    fn outgoing_only_is_provisional_and_received_finish_owns_five_seconds_through_zero() {
        let now = Instant::now();
        let (mut owner, mut updates) = make_owner(synthetic_metadata(5000), now);
        assert_eq!(state(&owner), SpellRecastState::LocalResetZero);
        drain(&mut updates);
        owner.outgoing(1, 5000, now);
        assert_eq!(
            owner.blocks_send(1, now),
            Some(SendBlock::ProvisionalThrottle)
        );
        assert_eq!(state(&owner), SpellRecastState::LocalResetZero);
        assert!(drain(&mut updates).is_empty());
        owner.effects(7, [None; 32]);
        let finish = now + Duration::from_millis(2500);
        owner.finish(7, 8, 1, Some(0), finish);
        assert_eq!(state(&owner), SpellRecastState::LocalResetZero);
        owner.finish(7, 4, 1, Some(5), finish);
        assert_eq!(state(&owner).next_seconds(), Some(5));
        assert!(owner.provisional.is_empty());
        assert_eq!(
            owner.blocks_send(1, now + Duration::from_millis(5001)),
            Some(SendBlock::ReceivedRecast)
        );
        owner.publish(finish + Duration::from_millis(4999));
        assert_eq!(state(&owner).next_seconds(), Some(1));
        assert_eq!(owner.blocks_send(1, finish + Duration::from_secs(5)), None);
        assert_eq!(
            state(&owner),
            SpellRecastState::Received {
                next_seconds: 0,
                basis: SpellRecastBasis::ReceivedDuration
            }
        );
    }

    #[test]
    fn tick_publication_is_integer_only_and_received_replacement_advances_revision() {
        let now = Instant::now();
        let (mut owner, mut updates) = make_owner(synthetic_metadata(5000), now);
        owner.effects(7, [None; 32]);
        owner.finish(7, 4, 1, Some(5), now);
        drain(&mut updates);
        let revision = owner.revision;
        for milliseconds in [0, 100, 200, 900, 999] {
            owner.publish(now + Duration::from_millis(milliseconds));
        }
        assert_eq!(owner.revision, revision);
        assert!(drain(&mut updates).is_empty());
        owner.publish(now + Duration::from_secs(1));
        assert_eq!(state(&owner).next_seconds(), Some(4));
        assert_eq!(drain(&mut updates).len(), 1);
        owner.finish(7, 4, 1, Some(5), now + Duration::from_secs(1));
        let revision = owner.revision;
        owner.finish(7, 4, 1, Some(5), now + Duration::from_millis(1100));
        assert_eq!(owner.revision, revision + 1);
        assert_eq!(drain(&mut updates).len(), 2);
    }

    #[test]
    fn effects_are_sampled_in_order_and_qualified_zero_removes_provisional_throttle() {
        let now = Instant::now();
        for effect in [48, 230] {
            let (mut owner, _) = make_owner(synthetic_metadata(5000), now);
            owner.outgoing(1, 30_000, now);
            owner.finish(7, 4, 1, Some(5), now);
            assert_eq!(
                state(&owner),
                SpellRecastState::Unavailable(SpellRecastUnavailable::MissingEffects)
            );
            assert_eq!(
                owner.blocks_send(1, now),
                Some(SendBlock::ProvisionalThrottle)
            );
            let mut effects = [None; 32];
            effects[31] = Some(effect);
            owner.effects(7, effects);
            owner.publish(now);
            assert_eq!(
                state(&owner),
                SpellRecastState::Unavailable(SpellRecastUnavailable::MissingEffects)
            );
            owner.finish(7, 4, 1, Some(5), now);
            assert_eq!(
                state(&owner),
                SpellRecastState::Received {
                    next_seconds: 0,
                    basis: SpellRecastBasis::EffectOverride
                }
            );
            assert_eq!(owner.blocks_send(1, now), None);
            owner.effects(7, [None; 32]);
            owner.publish(now);
            assert_eq!(state(&owner).next_seconds(), Some(0));
        }
        let (mut owner, _) = make_owner(synthetic_metadata(5000), now);
        owner.effects(7, [None; 32]);
        owner.finish(7, 4, 1, Some(5), now);
        let mut effects = [None; 32];
        effects[0] = Some(48);
        owner.effects(7, effects);
        owner.publish(now);
        assert_eq!(state(&owner).next_seconds(), Some(5));
    }

    #[test]
    fn duration_fallback_low_word_and_signed_tick_limits_preserve_unknowns() {
        let now = Instant::now();
        let (mut owner, _) = make_owner(synthetic_metadata(5000), now);
        owner.effects(7, [None; 32]);
        for (info, seconds, basis) in [
            (0, 5, SpellRecastBasis::MetadataFallback),
            (13, 13, SpellRecastBasis::ReceivedDuration),
            (0xABCD0005, 5, SpellRecastBasis::ReceivedDuration),
            (546, 546, SpellRecastBasis::ReceivedDuration),
        ] {
            owner.finish(7, 4, 1, Some(info), now);
            assert_eq!(
                state(&owner),
                SpellRecastState::Received {
                    next_seconds: seconds,
                    basis
                }
            );
        }
        for info in [Some(547), Some(0x8000), Some(0xFFFF), None] {
            owner.outgoing(1, 1000, now);
            owner.finish(7, 4, 1, info, now);
            assert_eq!(
                state(&owner),
                SpellRecastState::Unavailable(if info.is_none() {
                    SpellRecastUnavailable::MissingDuration
                } else {
                    SpellRecastUnavailable::UnsupportedDuration
                })
            );
            assert_eq!(
                owner.blocks_send(1, now),
                Some(SendBlock::ProvisionalThrottle)
            );
        }
        let (mut zero, _) = make_owner(synthetic_metadata(0), now);
        zero.effects(7, [None; 32]);
        zero.finish(7, 4, 1, Some(0), now);
        assert_eq!(
            state(&zero),
            SpellRecastState::Received {
                next_seconds: 0,
                basis: SpellRecastBasis::MetadataFallback
            }
        );
    }

    #[test]
    fn unsupported_duration_and_missing_metadata_do_not_turn_effects_into_permission() {
        let now = Instant::now();
        let (mut owner, _) = make_owner(synthetic_metadata(5000), now);
        let mut effects = [None; 32];
        effects[0] = Some(48);
        owner.effects(7, effects);
        owner.outgoing(1, 30_000, now);
        owner.finish(7, 4, 1, Some(547), now);
        assert_eq!(
            state(&owner),
            SpellRecastState::Unavailable(SpellRecastUnavailable::UnsupportedDuration)
        );
        assert_eq!(
            owner.blocks_send(1, now),
            Some(SendBlock::ProvisionalThrottle)
        );
        if let SpellMetadata::Synthetic(entries) = &mut owner.metadata {
            entries.remove(&1);
        }
        owner.finish(7, 4, 1, Some(5), now);
        assert_eq!(
            state(&owner),
            SpellRecastState::Unavailable(SpellRecastUnavailable::MissingMetadata)
        );
        assert_eq!(
            owner.blocks_send(1, now),
            Some(SendBlock::ProvisionalThrottle)
        );
    }

    #[test]
    fn wrong_inputs_do_not_replace_a_valid_entry_and_context_reset_does() {
        let now = Instant::now();
        let (mut owner, mut updates) = make_owner(synthetic_metadata(5000), now);
        owner.effects(7, [None; 32]);
        owner.finish(7, 4, 1, Some(5), now);
        let before = owner.last.clone();
        drain(&mut updates);
        for (actor, kind, id) in [
            (8, 4, 1),
            (0, 4, 1),
            (7, 8, 1),
            (7, 4, 0),
            (7, 4, 1024),
            (7, 4, 65537),
        ] {
            owner.finish(actor, kind, id, Some(1), now);
            assert_eq!(owner.last, before);
        }
        for actor in [0, 8] {
            owner.login(actor, 100, now);
            assert_eq!(owner.last, before);
        }
        assert!(drain(&mut updates).is_empty());
        owner.login(7, 100, now);
        assert_eq!(state(&owner), SpellRecastState::LocalResetZero);
        assert!(owner.last.as_ref().unwrap().epoch > before.unwrap().epoch);
        assert!(owner.effects.is_none());
        owner.invalidate(now);
        assert!(owner.last.is_none());
        assert!(drain(&mut updates).last().unwrap().projection.is_none());
    }

    #[test]
    fn absent_and_rejected_qualified_assets_never_publish_reset_zero_as_available() {
        let now = Instant::now();
        for metadata in [
            SpellMetadata::Missing,
            SpellMetadata::Rejected(Arc::new(SpellCatalogError::MetadataShape)),
        ] {
            let (mut owner, _) = make_owner(metadata, now);
            assert_eq!(
                state(&owner),
                SpellRecastState::Unavailable(SpellRecastUnavailable::MissingMetadata)
            );
            owner.effects(7, [None; 32]);
            owner.finish(7, 4, 1, Some(5), now);
            assert_eq!(
                state(&owner),
                SpellRecastState::Unavailable(SpellRecastUnavailable::MissingMetadata)
            );
        }
    }
    #[test]
    #[ignore = "requires explicit FFXI_DAT_PATH with the qualified October spell assets"]
    fn qualified_cure_fallback_and_received_duration_are_independent_from_outgoing_guard() {
        let root =
            ffxi_dat::DatRoot::open(std::env::var_os("FFXI_DAT_PATH").expect("set FFXI_DAT_PATH"))
                .unwrap()
                .with_overlays(Vec::new());
        let now = Instant::now();
        let metadata = SpellMetadata::open(&root);
        assert_eq!(
            metadata.source(),
            SpellRecastSource::QualifiedOriginalCatalog
        );
        assert_eq!(metadata.get(1).unwrap().recast_ms, 5000);
        let (mut owner, _) = make_owner(metadata, now);
        owner.effects(7, [None; 32]);
        owner.outgoing(1, 60_000, now);
        owner.finish(7, 4, 1, Some(0), now);
        assert_eq!(
            state(&owner),
            SpellRecastState::Received {
                next_seconds: 5,
                basis: SpellRecastBasis::MetadataFallback
            }
        );
        owner.finish(7, 4, 1, Some(2), now);
        assert_eq!(
            state(&owner),
            SpellRecastState::Received {
                next_seconds: 2,
                basis: SpellRecastBasis::ReceivedDuration
            }
        );
        assert_eq!(owner.blocks_send(1, now + Duration::from_secs(2)), None);
    }
}
