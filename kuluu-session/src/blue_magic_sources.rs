//! Serial Blue Magic receipts with explicit host connection contexts.

use crate::event_bus::EventSender;
use crate::state::{AgentEvent, SessionState, Stage};
use ffxi_proto::self_blue_magic::{ExtendedJob, SlotEditError, SlotEditRequest, BLUE_MAGE_JOB};
use kuluu_snapshot::{
    BlueMagicTableSource, CurrentJobOrigin, CurrentJobPair, SelfBlueMagicSources,
};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Clone, Debug, Default)]
pub struct BlueMagicReceiptState {
    floor: u64,
    active: Option<(u64, u32)>,
}

/// The received record an edit was made from. Any later receipt that changes the
/// record, or a new connection or zone, gives a different identity.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlueMagicSourceId {
    pub self_id: u32,
    pub zone_id: u16,
    pub epoch: u64,
    pub revision: u64,
}

impl BlueMagicSourceId {
    pub fn of(source: &SelfBlueMagicSources) -> Self {
        Self {
            self_id: source.self_id,
            zone_id: source.zone_id,
            epoch: source.epoch,
            revision: source.revision,
        }
    }
}

/// Why a set edit was not sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub(crate) enum EditRefusal {
    #[error("the record the edit was made from is no longer current")]
    NotCurrent,
    #[error("the current record holds no Blue Magic set matching the edit")]
    NotReceived,
    #[error(transparent)]
    Codec(SlotEditError),
}

pub(crate) struct BlueMagicReceiptScope {
    context: u64,
    self_id: Option<u32>,
    sender: Option<EventSender>,
    fresh: bool,
    retired: bool,
    prebinding_record: bool,
    source: Option<SelfBlueMagicSources>,
}

impl BlueMagicReceiptScope {
    pub(crate) fn new(fresh: bool) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let context = NEXT
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |value| {
                value.checked_add(1)
            })
            .expect("Blue Magic source context exhausted");
        Self {
            context,
            self_id: None,
            sender: None,
            fresh,
            retired: false,
            prebinding_record: false,
            source: None,
        }
    }

    /// Starts a host map context after local bootstrap completion, before any receipt publication.
    pub(crate) fn start(&mut self, self_id: u32, tx: &EventSender) {
        if self_id == 0 || self.self_id.is_some() || self.retired {
            return;
        }
        self.self_id = Some(self_id);
        self.sender = Some(tx.clone());
        let _ = tx.send(AgentEvent::BlueMagicContextStarted {
            context: self.context,
            self_id,
        });
    }

    pub(crate) fn retire(&mut self, tx: &EventSender) {
        if self.retired {
            return;
        }
        self.retired = true;
        self.source = None;
        if self.self_id.is_some() {
            let _ = tx.send(AgentEvent::BlueMagicContextEnded {
                context: self.context,
            });
        }
    }

    /// Builds the request for one set edit, only while the record the edit names is
    /// still this connection's current one. A `slot` of `None` removes every set spell.
    pub(crate) fn edit_request(
        &self,
        from: Option<BlueMagicSourceId>,
        table: u8,
        opaque_prefix: [u8; 2],
        selected: [u8; 20],
        slot: Option<u8>,
        command: u8,
    ) -> Result<SlotEditRequest, EditRefusal> {
        let source = self
            .source
            .as_ref()
            .filter(|source| !self.retired && Some(BlueMagicSourceId::of(source)) == from)
            .ok_or(EditRefusal::NotCurrent)?;
        let table = usize::from(table);
        let job = source
            .jobs
            .and_then(|jobs| [jobs.main, jobs.sub].get(table).copied());
        let received = BlueMagicTableSource::ReceivedBlue {
            selected,
            opaque_prefix: Some(opaque_prefix),
        };
        if job != Some(BLUE_MAGE_JOB) || source.tables.get(table) != Some(&received) {
            return Err(EditRefusal::NotReceived);
        }
        let record = ExtendedJob {
            job: BLUE_MAGE_JOB,
            table,
            opaque_prefix,
            selected,
        };
        match slot {
            Some(slot) => record.slot_edit(usize::from(slot), command),
            None => record.remove_all(),
        }
        .map_err(EditRefusal::Codec)
    }

    pub(crate) fn login(&mut self, self_id: u32, zone: u16, body: &[u8], tx: &EventSender) {
        if self_id == 0 || zone == 0 || self.retired {
            return;
        }
        self.start(self_id, tx);
        if self.self_id != Some(self_id)
            || self
                .source
                .as_ref()
                .is_some_and(|source| source.zone_id != zone)
        {
            self.retire(tx);
            return;
        }
        // One fresh host request grants one LOGIN projection. Warm duplicates cannot rearm it.
        if self.source.is_some() {
            return;
        }
        let jobs = self
            .fresh
            .then(|| ffxi_proto::current_job_sources::login_jobs(body).ok())
            .flatten()
            .map(|pair| CurrentJobPair {
                main: pair[0],
                sub: pair[1],
                origin: CurrentJobOrigin::Login,
            });
        let initialized = self.fresh && !self.prebinding_record && jobs.is_some();
        self.fresh = false;
        self.source = Some(SelfBlueMagicSources {
            self_id,
            zone_id: zone,
            epoch: self.context,
            revision: 1,
            jobs,
            tables: std::array::from_fn(|_| {
                if initialized {
                    BlueMagicTableSource::InitializedMarkerZero
                } else {
                    BlueMagicTableSource::Unknown
                }
            }),
        });
        self.publish(tx);
    }

    fn publish(&self, tx: &EventSender) {
        if let Some(source) = &self.source {
            let _ = tx.send(AgentEvent::SelfBlueMagicSource {
                zone_id: source.zone_id,
                source: Box::new(source.clone()),
            });
        }
    }

    pub(crate) fn observe(&mut self, opcode: u16, body: &[u8], tx: &EventSender) {
        use ffxi_proto::{map::s2c, self_blue_magic};
        if self.retired {
            return;
        }
        let Some(source) = &mut self.source else {
            if opcode == self_blue_magic::EXTENDED_JOB_OPCODE
                && matches!(self_blue_magic::ExtendedJob::decode(body), Ok(Some(_)))
            {
                // Complete prebinding records lack current-job provenance; startup is no longer witnessed.
                self.prebinding_record = true;
            }
            return;
        };
        let before = source.clone();
        match opcode {
            s2c::JOB_INFO => {
                let Ok(pair) = ffxi_proto::current_job_sources::job_info_jobs(body) else {
                    return;
                };
                if source.jobs.map(|jobs| [jobs.main, jobs.sub]) != Some(pair) {
                    // Conservative host contradiction policy, independent from original getter retention.
                    source.tables = std::array::from_fn(|_| BlueMagicTableSource::Unknown);
                }
                source.jobs = Some(CurrentJobPair {
                    main: pair[0],
                    sub: pair[1],
                    origin: CurrentJobOrigin::JobInfo,
                });
            }
            self_blue_magic::EXTENDED_JOB_OPCODE => {
                let Ok(Some(record)) = self_blue_magic::ExtendedJob::decode(body) else {
                    return;
                };
                let Some(jobs) = source.jobs else {
                    return;
                };
                if record.job != [jobs.main, jobs.sub][record.table] {
                    return;
                }
                source.tables[record.table] = if record.job == 16 {
                    BlueMagicTableSource::ReceivedBlue {
                        selected: record.selected,
                        opaque_prefix: Some(record.opaque_prefix),
                    }
                } else {
                    BlueMagicTableSource::ReceivedOtherJob { job: record.job }
                };
            }
            _ => return,
        }
        if *source != before {
            source.revision = source
                .revision
                .checked_add(1)
                .expect("Blue Magic source revision exhausted");
            self.publish(tx);
        }
    }
}

impl Drop for BlueMagicReceiptScope {
    fn drop(&mut self) {
        // All map exits retire the context, including errors before a source was published.
        if let Some(sender) = self.sender.take() {
            self.retire(&sender);
        }
    }
}

impl SessionState {
    fn clear_blue_magic_sources(&mut self) -> bool {
        let changed = self.self_blue_magic_sources.take().is_some()
            || self.blue_magic_receipts.active.is_some();
        if let Some((context, _)) = self.blue_magic_receipts.active.take() {
            self.blue_magic_receipts.floor = self.blue_magic_receipts.floor.max(context);
        }
        changed
    }

    pub(crate) fn fold_blue_magic_sources(&mut self, event: &AgentEvent) -> bool {
        match event {
            AgentEvent::BlueMagicContextStarted { context, self_id } => {
                if *context <= self.blue_magic_receipts.floor
                    || *self_id == 0
                    || self.char_id != Some(*self_id)
                    || !matches!(
                        self.stage,
                        Stage::MapBootstrap | Stage::Zoning | Stage::InZone
                    )
                    || self
                        .blue_magic_receipts
                        .active
                        .is_some_and(|(active, _)| *context <= active)
                {
                    return false;
                }
                self.clear_blue_magic_sources();
                self.blue_magic_receipts.active = Some((*context, *self_id));
                true
            }
            AgentEvent::BlueMagicContextEnded { context } => {
                if self
                    .blue_magic_receipts
                    .active
                    .is_some_and(|(active, _)| active == *context)
                {
                    self.clear_blue_magic_sources()
                } else {
                    false
                }
            }
            AgentEvent::SelfBlueMagicSource { zone_id, source } => {
                if self.blue_magic_receipts.active != Some((source.epoch, source.self_id))
                    || self.char_id != Some(source.self_id)
                    || self.zone_id != Some(*zone_id)
                    || source.zone_id != *zone_id
                    || *zone_id == 0
                    || !matches!(
                        self.stage,
                        Stage::MapBootstrap | Stage::Zoning | Stage::InZone
                    )
                    || source.revision == 0
                    || self
                        .self_blue_magic_sources
                        .as_ref()
                        .is_some_and(|old| source.revision <= old.revision)
                {
                    return false;
                }
                self.self_blue_magic_sources = Some((**source).clone());
                true
            }
            AgentEvent::Connected {
                account_id,
                char_id,
                zone_id,
                ..
            } => {
                // The first self LOGIN replaces the placeholder zone; only a bound source can contradict it.
                if self.char_id != Some(*char_id)
                    || self
                        .self_blue_magic_sources
                        .as_ref()
                        .is_some_and(|source| source.zone_id != *zone_id)
                    || (*account_id != 0
                        && self
                            .account_id
                            .is_some_and(|old| old != 0 && old != *account_id))
                {
                    self.clear_blue_magic_sources()
                } else {
                    false
                }
            }
            AgentEvent::ZoneChanged { to, .. } => {
                if self
                    .self_blue_magic_sources
                    .as_ref()
                    .is_some_and(|source| source.zone_id != *to)
                {
                    self.clear_blue_magic_sources()
                } else {
                    false
                }
            }
            AgentEvent::Disconnected { .. } => self.clear_blue_magic_sources(),
            AgentEvent::StageChanged { stage }
                if *stage != Stage::InZone
                    && !(self.stage == Stage::MapBootstrap && *stage == Stage::Zoning) =>
            {
                self.clear_blue_magic_sources()
            }
            AgentEvent::EntityRemoved { id } if self.char_id == Some(*id) => {
                self.clear_blue_magic_sources()
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffxi_proto::{map::s2c, self_blue_magic};

    fn login_body() -> [u8; 180] {
        let mut body = [0; 180];
        body[176] = 16;
        body[179] = 16;
        body
    }
    fn record(table: u8, job: u8, value: u8) -> [u8; 156] {
        let mut body = [0; 156];
        body[0] = job;
        body[1] = table;
        body[4..24].fill(value);
        body
    }
    fn state() -> SessionState {
        SessionState {
            stage: Stage::Zoning,
            char_id: Some(7),
            zone_id: Some(231),
            account_id: Some(19),
            zone_generation: 3,
            ..Default::default()
        }
    }
    fn drain(
        rx: &mut tokio::sync::broadcast::Receiver<AgentEvent>,
        state: &mut SessionState,
    ) -> usize {
        let mut count = 0;
        while let Ok(event) = rx.try_recv() {
            assert!(state.apply_event(&event));
            count += 1;
        }
        count
    }

    #[test]
    fn opaque_metadata_is_atomic_scoped_and_revises_without_selection_changes() {
        let (tx, mut rx) = EventSender::channel(64);
        let mut scope = BlueMagicReceiptScope::new(true);
        let mut state = state();
        scope.login(7, 231, &login_body(), &tx);
        drain(&mut rx, &mut state);
        for table in 0..=1 {
            let mut body = record(table, 16, 35);
            body[2..4].copy_from_slice(&[0xa5, 0x5a]);
            scope.observe(self_blue_magic::EXTENDED_JOB_OPCODE, &body, &tx);
            assert_eq!(drain(&mut rx, &mut state), 1);
            let before = state.self_blue_magic_sources.clone().unwrap();
            assert_eq!(
                before.tables[usize::from(table)],
                BlueMagicTableSource::ReceivedBlue {
                    selected: [35; 20],
                    opaque_prefix: Some([0xa5, 0x5a]),
                }
            );
            scope.observe(self_blue_magic::EXTENDED_JOB_OPCODE, &body, &tx);
            assert!(rx.try_recv().is_err());
            body[2] = 0xff;
            scope.observe(self_blue_magic::EXTENDED_JOB_OPCODE, &body, &tx);
            assert_eq!(drain(&mut rx, &mut state), 1);
            let after = state.self_blue_magic_sources.clone().unwrap();
            assert_eq!(after.epoch, before.epoch);
            assert_eq!(after.revision, before.revision + 1);
            assert_eq!(
                after.tables[usize::from(table)],
                BlueMagicTableSource::ReceivedBlue {
                    selected: [35; 20],
                    opaque_prefix: Some([0xff, 0x5a]),
                }
            );
            let snapshot = crate::wire_translate::state_to_snapshot(&state);
            assert_eq!(snapshot.self_blue_magic_sources, Some(after));
        }
        scope.retire(&tx);
        drain(&mut rx, &mut state);
        assert!(state.self_blue_magic_sources.is_none());
    }

    #[test]
    fn an_edit_is_built_only_from_the_current_record() {
        let (tx, mut rx) = EventSender::channel(64);
        let mut scope = BlueMagicReceiptScope::new(true);
        let mut state = state();
        scope.login(7, 231, &login_body(), &tx);
        let unreceived = BlueMagicSourceId {
            self_id: 7,
            zone_id: 231,
            epoch: scope.context,
            revision: 1,
        };
        assert_eq!(
            scope.edit_request(Some(unreceived), 0, [0; 2], [0; 20], Some(0), 5),
            Err(EditRefusal::NotReceived)
        );
        scope.observe(
            self_blue_magic::EXTENDED_JOB_OPCODE,
            &record(0, 16, 35),
            &tx,
        );
        drain(&mut rx, &mut state);
        let current = BlueMagicSourceId::of(state.self_blue_magic_sources.as_ref().unwrap());
        let edit = |scope: &BlueMagicReceiptScope, from| {
            scope.edit_request(Some(from), 0, [0; 2], [35; 20], Some(2), 5)
        };
        let request = edit(&scope, current).unwrap();
        assert_eq!(request.body()[0], 5);
        assert_eq!(&request.body()[4..8], &[16, 0, 0, 0]);
        assert_eq!(request.body()[10], 5);
        for foreign in [
            BlueMagicSourceId {
                self_id: 8,
                ..current
            },
            BlueMagicSourceId {
                zone_id: 232,
                ..current
            },
            BlueMagicSourceId {
                epoch: current.epoch + 1,
                ..current
            },
            unreceived,
        ] {
            assert_eq!(edit(&scope, foreign), Err(EditRefusal::NotCurrent));
        }
        for (table, prefix, selected) in [
            (1, [0; 2], [35; 20]),
            (2, [0; 2], [35; 20]),
            (0, [1, 0], [35; 20]),
            (0, [0; 2], [36; 20]),
        ] {
            assert_eq!(
                scope.edit_request(Some(current), table, prefix, selected, Some(2), 5),
                Err(EditRefusal::NotReceived),
                "{table} {prefix:?}"
            );
        }
        assert_eq!(
            scope.edit_request(Some(current), 0, [0; 2], [35; 20], Some(2), 35),
            Err(EditRefusal::Codec(SlotEditError::Unchanged))
        );
        let mut changed = record(0, 16, 35);
        changed[2] = 1;
        scope.observe(self_blue_magic::EXTENDED_JOB_OPCODE, &changed, &tx);
        assert_eq!(edit(&scope, current), Err(EditRefusal::NotCurrent));
        scope.retire(&tx);
        assert_eq!(edit(&scope, current), Err(EditRefusal::NotCurrent));
    }

    #[test]
    fn complete_independent_tables_preserve_zero_and_255_atomically() {
        let (tx, mut rx) = EventSender::channel(64);
        let mut scope = BlueMagicReceiptScope::new(true);
        let mut state = state();
        scope.login(7, 231, &login_body(), &tx);
        drain(&mut rx, &mut state);
        assert_eq!(
            state
                .self_blue_magic_sources
                .as_ref()
                .unwrap()
                .selected_index(0, 0),
            Some(0)
        );
        scope.observe(
            self_blue_magic::EXTENDED_JOB_OPCODE,
            &record(0, 16, 255),
            &tx,
        );
        scope.observe(self_blue_magic::EXTENDED_JOB_OPCODE, &record(1, 16, 0), &tx);
        assert_eq!(drain(&mut rx, &mut state), 2);
        let source = state.self_blue_magic_sources.clone().unwrap();
        assert_eq!(source.revision, 3);
        for slot in 0..20 {
            assert_eq!(source.selected_index(0, slot), Some(255));
            assert_eq!(source.selected_index(1, slot), Some(0));
        }
        scope.observe(self_blue_magic::EXTENDED_JOB_OPCODE, &record(1, 16, 0), &tx);
        scope.observe(self_blue_magic::EXTENDED_JOB_OPCODE, &record(0, 1, 10), &tx);
        scope.observe(
            self_blue_magic::EXTENDED_JOB_OPCODE,
            &record(2, 16, 10),
            &tx,
        );
        for length in 0..156 {
            scope.observe(
                self_blue_magic::EXTENDED_JOB_OPCODE,
                &record(0, 16, 1)[..length],
                &tx,
            );
        }
        assert!(rx.try_recv().is_err());
        assert_eq!(state.self_blue_magic_sources, Some(source));
    }

    #[test]
    fn bound_receipts_gate_extent_selector_and_per_table_job() {
        let (tx, mut rx) = EventSender::channel(64);
        let mut scope = BlueMagicReceiptScope::new(true);
        let mut state = state();
        let mut login = login_body();
        login[179] = 1;
        scope.login(7, 231, &login, &tx);
        drain(&mut rx, &mut state);
        let initial = state.self_blue_magic_sources.clone().unwrap();
        for table in 2..=255 {
            scope.observe(
                self_blue_magic::EXTENDED_JOB_OPCODE,
                &record(table, 16, 8),
                &tx,
            );
        }
        // Sub reads the cached sub job only, so a Blue record for table 1 does not match sub job 1.
        scope.observe(self_blue_magic::EXTENDED_JOB_OPCODE, &record(1, 16, 8), &tx);
        scope.observe(self_blue_magic::EXTENDED_JOB_OPCODE, &record(0, 1, 8), &tx);
        assert!(rx.try_recv().is_err());
        assert_eq!(state.self_blue_magic_sources, Some(initial));

        // Bytes after the complete 156-byte body are framer-owned and do not alter the receipt.
        let mut body = [0xee; 160];
        body[..156].copy_from_slice(&record(0, 16, 0));
        let distinct = std::array::from_fn::<u8, 20, _>(|slot| [0, 255, 1, 254][slot % 4]);
        body[4..24].copy_from_slice(&distinct);
        scope.observe(self_blue_magic::EXTENDED_JOB_OPCODE, &body, &tx);
        scope.observe(self_blue_magic::EXTENDED_JOB_OPCODE, &body[..156], &tx);
        assert_eq!(drain(&mut rx, &mut state), 1);
        scope.observe(self_blue_magic::EXTENDED_JOB_OPCODE, &record(1, 1, 8), &tx);
        assert_eq!(drain(&mut rx, &mut state), 1);
        let snapshot = crate::wire_translate::state_to_snapshot(&state);
        let source = snapshot.self_blue_magic_sources.unwrap();
        assert_eq!(source.revision, 3);
        assert_eq!(
            source.tables,
            [
                BlueMagicTableSource::ReceivedBlue {
                    selected: distinct,
                    opaque_prefix: Some([0, 0]),
                },
                BlueMagicTableSource::ReceivedOtherJob { job: 1 },
            ]
        );
        for (slot, &value) in distinct.iter().enumerate() {
            assert_eq!(source.selected_index(0, slot), Some(value));
            assert_eq!(source.selected_index(1, slot), Some(0));
        }
    }

    #[test]
    fn prebinding_or_missing_jobs_cannot_manufacture_initialized_markers() {
        for early in [false, true] {
            for qualified_jobs in [false, true] {
                let (tx, mut rx) = EventSender::channel(64);
                let mut scope = BlueMagicReceiptScope::new(true);
                if early {
                    scope.observe(self_blue_magic::EXTENDED_JOB_OPCODE, &record(0, 16, 8), &tx);
                }
                assert!(rx.try_recv().is_err());
                let body = login_body();
                scope.login(
                    7,
                    231,
                    if qualified_jobs { &body } else { &body[..179] },
                    &tx,
                );
                let mut state = state();
                drain(&mut rx, &mut state);
                let source = state.self_blue_magic_sources.as_ref().unwrap();
                assert_eq!(source.jobs.is_some(), qualified_jobs);
                assert_eq!(
                    source.tables[0],
                    if qualified_jobs && !early {
                        BlueMagicTableSource::InitializedMarkerZero
                    } else {
                        BlueMagicTableSource::Unknown
                    }
                );
                if !qualified_jobs {
                    scope.observe(self_blue_magic::EXTENDED_JOB_OPCODE, &record(0, 16, 8), &tx);
                    assert!(rx.try_recv().is_err());
                }
            }
        }
    }

    #[test]
    fn prebinding_incomplete_and_unsupported_records_are_inert() {
        let mut inputs = (0..156)
            .map(|length| record(0, 16, 8)[..length].to_vec())
            .collect::<Vec<_>>();
        inputs.extend((2..=255).map(|table| record(table, 16, 8).to_vec()));
        for body in inputs {
            let (tx, mut rx) = EventSender::channel(64);
            let mut scope = BlueMagicReceiptScope::new(true);
            scope.observe(self_blue_magic::EXTENDED_JOB_OPCODE, &body, &tx);
            scope.login(7, 231, &login_body(), &tx);
            let mut state = state();
            drain(&mut rx, &mut state);
            assert_eq!(
                state.self_blue_magic_sources.as_ref().unwrap().tables,
                [
                    BlueMagicTableSource::InitializedMarkerZero,
                    BlueMagicTableSource::InitializedMarkerZero
                ]
            );
        }
    }

    #[test]
    fn job_info_is_separate_from_clistatus_and_invalidates_changed_jobs() {
        let (tx, mut rx) = EventSender::channel(64);
        let mut scope = BlueMagicReceiptScope::new(true);
        let mut state = state();
        scope.login(7, 231, &login_body(), &tx);
        scope.observe(self_blue_magic::EXTENDED_JOB_OPCODE, &record(0, 16, 8), &tx);
        drain(&mut rx, &mut state);
        let before = state.self_blue_magic_sources.clone();
        scope.observe(s2c::CLISTATUS, &[0; 256], &tx);
        scope.observe(s2c::ABIL_RECAST, &[0; 256], &tx);
        for length in 0..128 {
            scope.observe(s2c::JOB_INFO, &vec![0; length], &tx);
        }
        assert!(rx.try_recv().is_err());
        assert_eq!(state.self_blue_magic_sources, before);
        let mut jobs = [0; 128];
        jobs[4] = 1;
        jobs[7] = 16;
        scope.observe(s2c::JOB_INFO, &jobs, &tx);
        drain(&mut rx, &mut state);
        let source = state.self_blue_magic_sources.as_ref().unwrap();
        assert_eq!(source.jobs.unwrap().origin, CurrentJobOrigin::JobInfo);
        assert_eq!(
            source.tables,
            [BlueMagicTableSource::Unknown, BlueMagicTableSource::Unknown]
        );
        scope.observe(self_blue_magic::EXTENDED_JOB_OPCODE, &record(0, 16, 9), &tx);
        assert!(rx.try_recv().is_err());
        scope.observe(
            self_blue_magic::EXTENDED_JOB_OPCODE,
            &record(0, 1, 255),
            &tx,
        );
        drain(&mut rx, &mut state);
        assert_eq!(
            state
                .self_blue_magic_sources
                .as_ref()
                .unwrap()
                .selected_index(0, 0),
            Some(0)
        );
        assert_eq!(
            state.self_blue_magic_sources.as_ref().unwrap().tables[0],
            BlueMagicTableSource::ReceivedOtherJob { job: 1 }
        );
        scope.observe(self_blue_magic::EXTENDED_JOB_OPCODE, &record(0, 1, 42), &tx);
        assert!(
            rx.try_recv().is_err(),
            "opaque other-job prefix is not a semantic selection change"
        );
        assert!(!state.ability_recasts_received);
        assert!(state.received_clistatus_jobs.is_none());
        assert!(state.job_info.is_none());
    }

    #[test]
    fn warm_duplicates_preserve_received_tables_and_job_info_provenance() {
        let (tx, mut rx) = EventSender::channel(64);
        let mut scope = BlueMagicReceiptScope::new(true);
        let mut state = state();
        scope.login(7, 231, &login_body(), &tx);
        scope.observe(self_blue_magic::EXTENDED_JOB_OPCODE, &record(0, 16, 8), &tx);
        let mut jobs = [0; 128];
        jobs[4] = 16;
        jobs[7] = 16;
        scope.observe(s2c::JOB_INFO, &jobs, &tx);
        drain(&mut rx, &mut state);
        let before = state.self_blue_magic_sources.clone();
        scope.login(7, 231, &[0; 180], &tx);
        assert!(rx.try_recv().is_err());
        state.apply_event(&AgentEvent::ZoneChanged {
            from: Some(231),
            to: 231,
            myroom: None,
            mog_zone_flag: false,
        });
        assert_eq!(state.self_blue_magic_sources, before);
        scope.observe(self_blue_magic::EXTENDED_JOB_OPCODE, &record(1, 16, 9), &tx);
        drain(&mut rx, &mut state);
        assert_eq!(
            state
                .self_blue_magic_sources
                .as_ref()
                .unwrap()
                .jobs
                .unwrap()
                .origin,
            CurrentJobOrigin::JobInfo
        );
        assert_eq!(
            state
                .self_blue_magic_sources
                .as_ref()
                .unwrap()
                .selected_index(0, 0),
            Some(8)
        );
    }

    #[test]
    fn retarget_context_needs_job_info_and_never_manufactures_initialization() {
        let (tx, mut rx) = EventSender::channel(64);
        let mut scope = BlueMagicReceiptScope::new(false);
        let mut state = state();
        scope.start(7, &tx);
        drain(&mut rx, &mut state);
        state.apply_event(&AgentEvent::Connected {
            account_id: 0,
            char_id: 7,
            character: "Self".into(),
            zone_id: 232,
        });
        state.apply_event(&AgentEvent::ZoneChanged {
            from: Some(231),
            to: 232,
            myroom: None,
            mog_zone_flag: false,
        });
        scope.login(7, 232, &login_body(), &tx);
        drain(&mut rx, &mut state);
        assert!(state
            .self_blue_magic_sources
            .as_ref()
            .unwrap()
            .jobs
            .is_none());
        scope.observe(self_blue_magic::EXTENDED_JOB_OPCODE, &record(0, 16, 8), &tx);
        assert!(rx.try_recv().is_err());
        let mut jobs = [0; 128];
        jobs[4] = 16;
        jobs[7] = 16;
        scope.observe(s2c::JOB_INFO, &jobs, &tx);
        scope.observe(self_blue_magic::EXTENDED_JOB_OPCODE, &record(1, 16, 8), &tx);
        drain(&mut rx, &mut state);
        let source = state.self_blue_magic_sources.as_ref().unwrap();
        assert_eq!(source.selected_index(0, 0), None);
        assert_eq!(source.selected_index(1, 0), Some(8));
        assert_eq!(source.jobs.unwrap().origin, CurrentJobOrigin::JobInfo);
        scope.observe(self_blue_magic::EXTENDED_JOB_OPCODE, &record(0, 16, 8), &tx);
        drain(&mut rx, &mut state);
        assert_eq!(
            state
                .self_blue_magic_sources
                .as_ref()
                .unwrap()
                .selected_index(0, 0),
            Some(8)
        );
        scope.login(7, 233, &login_body(), &tx);
        drain(&mut rx, &mut state);
        assert!(state.self_blue_magic_sources.is_none());
        scope.login(7, 231, &login_body(), &tx);
        scope.observe(s2c::JOB_INFO, &jobs, &tx);
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn actual_bootstrap_order_keeps_admitted_sources_until_later_zoning() {
        let (tx, mut rx) = EventSender::channel(64);
        let mut scope = BlueMagicReceiptScope::new(true);
        let mut state = SessionState {
            stage: Stage::MapBootstrap,
            ..Default::default()
        };
        state.apply_event(&AgentEvent::Connected {
            account_id: 0,
            char_id: 7,
            character: "Self".into(),
            zone_id: 0,
        });
        state.apply_event(&AgentEvent::StageChanged {
            stage: Stage::Zoning,
        });
        // The first self LOGIN replaces the placeholder zone after context creation.
        scope.start(7, &tx);
        drain(&mut rx, &mut state);
        state.apply_event(&AgentEvent::Connected {
            account_id: 0,
            char_id: 7,
            character: "Self".into(),
            zone_id: 231,
        });
        state.apply_event(&AgentEvent::ZoneChanged {
            from: None,
            to: 231,
            myroom: None,
            mog_zone_flag: false,
        });
        scope.login(7, 231, &login_body(), &tx);
        scope.observe(self_blue_magic::EXTENDED_JOB_OPCODE, &record(0, 16, 8), &tx);
        drain(&mut rx, &mut state);
        state.apply_event(&AgentEvent::StageChanged {
            stage: Stage::InZone,
        });
        assert_eq!(
            state
                .self_blue_magic_sources
                .as_ref()
                .unwrap()
                .selected_index(0, 0),
            Some(8)
        );
        state.apply_event(&AgentEvent::ZoneChanged {
            from: None,
            to: 231,
            myroom: None,
            mog_zone_flag: false,
        });
        scope.login(7, 231, &[0; 180], &tx);
        assert!(rx.try_recv().is_err());
        assert_eq!(
            state
                .self_blue_magic_sources
                .as_ref()
                .unwrap()
                .selected_index(0, 0),
            Some(8)
        );
        state.apply_event(&AgentEvent::StageChanged {
            stage: Stage::Zoning,
        });
        assert!(state.self_blue_magic_sources.is_none());
    }

    #[test]
    fn account_and_self_contradictions_retire_even_before_first_source() {
        for (account_id, char_id) in [(20, 7), (0, 8)] {
            let (tx, mut rx) = EventSender::channel(64);
            let mut scope = BlueMagicReceiptScope::new(true);
            let mut state = state();
            scope.start(7, &tx);
            let start = rx.try_recv().unwrap();
            assert!(state.apply_event(&start));
            assert!(state.self_blue_magic_sources.is_none());
            state.apply_event(&AgentEvent::Connected {
                account_id,
                char_id,
                character: "Changed".into(),
                zone_id: 232,
            });
            assert!(state.blue_magic_receipts.active.is_none());
            assert!(!state.apply_event(&start));
        }
    }

    #[test]
    fn scope_drop_retires_unpublished_context_and_explicit_end_is_not_duplicated() {
        let (tx, mut rx) = EventSender::channel(64);
        let mut scope = BlueMagicReceiptScope::new(true);
        let mut state = state();
        scope.start(7, &tx);
        let start = rx.try_recv().unwrap();
        assert!(state.apply_event(&start));
        assert!(state.self_blue_magic_sources.is_none());
        drop(scope);
        let ended = rx.try_recv().unwrap();
        assert!(matches!(ended, AgentEvent::BlueMagicContextEnded { .. }));
        assert!(state.apply_event(&ended));
        assert!(!state.apply_event(&start));
        assert!(rx.try_recv().is_err());
        let mut next = BlueMagicReceiptScope::new(false);
        next.start(7, &tx);
        assert!(state.apply_event(&rx.try_recv().unwrap()));
        next.retire(&tx);
        drop(next);
        assert!(state.apply_event(&rx.try_recv().unwrap()));
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn retired_context_rejects_never_applied_source_and_replayed_start() {
        let (tx, mut rx) = EventSender::channel(64);
        let mut scope = BlueMagicReceiptScope::new(true);
        let mut state = state();
        scope.login(7, 231, &login_body(), &tx);
        let start = rx.try_recv().unwrap();
        let unseen = rx.try_recv().unwrap();
        assert!(state.apply_event(&start));
        state.apply_event(&AgentEvent::StageChanged {
            stage: Stage::Zoning,
        });
        assert!(!state.apply_event(&unseen));
        assert!(!state.apply_event(&start));
        let mut next = BlueMagicReceiptScope::new(false);
        next.login(7, 231, &login_body(), &tx);
        drain(&mut rx, &mut state);
        assert!(!state.apply_event(&unseen));
    }

    #[test]
    fn origin_only_job_update_preserves_tables_but_missing_jobs_stay_unknown_until_receipt() {
        let (tx, mut rx) = EventSender::channel(64);
        let mut scope = BlueMagicReceiptScope::new(true);
        let mut state = state();
        scope.login(7, 231, &login_body(), &tx);
        scope.observe(
            self_blue_magic::EXTENDED_JOB_OPCODE,
            &record(0, 16, 17),
            &tx,
        );
        drain(&mut rx, &mut state);
        let tables = state
            .self_blue_magic_sources
            .as_ref()
            .unwrap()
            .tables
            .clone();
        let mut jobs = [0; 128];
        jobs[4] = 16;
        jobs[7] = 16;
        scope.observe(s2c::JOB_INFO, &jobs, &tx);
        assert_eq!(drain(&mut rx, &mut state), 1);
        assert_eq!(
            state.self_blue_magic_sources.as_ref().unwrap().tables,
            tables
        );
        scope.observe(s2c::JOB_INFO, &jobs, &tx);
        assert!(rx.try_recv().is_err());
        let mut scope = BlueMagicReceiptScope::new(true);
        scope.login(7, 231, &[], &tx);
        drain(&mut rx, &mut state);
        scope.observe(s2c::JOB_INFO, &jobs, &tx);
        drain(&mut rx, &mut state);
        assert_eq!(
            state
                .self_blue_magic_sources
                .as_ref()
                .unwrap()
                .selected_index(0, 0),
            None
        );
        scope.observe(self_blue_magic::EXTENDED_JOB_OPCODE, &record(0, 16, 0), &tx);
        drain(&mut rx, &mut state);
        assert_eq!(
            state
                .self_blue_magic_sources
                .as_ref()
                .unwrap()
                .selected_index(0, 0),
            Some(0)
        );
        assert_eq!(
            state
                .self_blue_magic_sources
                .as_ref()
                .unwrap()
                .selected_index(1, 0),
            None
        );
    }

    #[test]
    fn identity_context_and_revision_reject_stale_publication() {
        let (tx, mut rx) = EventSender::channel(64);
        let mut scope = BlueMagicReceiptScope::new(true);
        let mut state = state();
        scope.login(7, 231, &login_body(), &tx);
        let start = rx.try_recv().unwrap();
        assert!(state.apply_event(&start));
        let original = rx.try_recv().unwrap();
        assert!(state.apply_event(&original));
        assert!(!state.apply_event(&original));
        let source = state.self_blue_magic_sources.clone().unwrap();
        state.apply_event(&AgentEvent::Connected {
            account_id: 0,
            char_id: 7,
            character: "Self".into(),
            zone_id: 231,
        });
        assert_eq!(state.self_blue_magic_sources, Some(source.clone()));
        assert_eq!(state.account_id, Some(19));
        let mut wrong = source.clone();
        wrong.self_id = 8;
        wrong.revision += 1;
        assert!(!state.apply_event(&AgentEvent::SelfBlueMagicSource {
            zone_id: 231,
            source: Box::new(wrong)
        }));
        assert!(!state.apply_event(&AgentEvent::SelfBlueMagicSource {
            zone_id: 232,
            source: Box::new(source)
        }));
        state.apply_event(&AgentEvent::Disconnected {
            reason: "done".into(),
        });
        assert!(state.self_blue_magic_sources.is_none());
        state.stage = Stage::Zoning;
        assert!(!state.apply_event(&original));
    }

    #[test]
    fn map_actor_account_and_stage_loss_clear_sources_independently_of_presentation() {
        let resets = [
            AgentEvent::ZoneChanged {
                from: Some(231),
                to: 232,
                myroom: None,
                mog_zone_flag: false,
            },
            AgentEvent::EntityRemoved { id: 7 },
            AgentEvent::Connected {
                account_id: 20,
                char_id: 7,
                character: "Self".into(),
                zone_id: 231,
            },
            AgentEvent::Connected {
                account_id: 19,
                char_id: 8,
                character: "Other".into(),
                zone_id: 231,
            },
            AgentEvent::Connected {
                account_id: 19,
                char_id: 7,
                character: "Self".into(),
                zone_id: 232,
            },
            AgentEvent::StageChanged {
                stage: Stage::InZone,
            },
        ];
        for reset in resets {
            let (tx, mut rx) = EventSender::channel(64);
            let mut scope = BlueMagicReceiptScope::new(true);
            let mut state = state();
            scope.login(7, 231, &login_body(), &tx);
            drain(&mut rx, &mut state);
            if matches!(reset, AgentEvent::StageChanged { .. }) {
                state.stage = Stage::InZone;
                state.apply_event(&AgentEvent::StageChanged {
                    stage: Stage::Zoning,
                });
            } else {
                state.apply_event(&reset);
            }
            assert!(crate::wire_translate::state_to_snapshot(&state)
                .self_blue_magic_sources
                .is_none());
        }
    }
}
