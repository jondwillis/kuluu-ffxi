//! The event work store that outlives an event.
//!
//! Each event starts with its own Work_Zone, but the parameter extension and the
//! script words keep the values the earlier events left
//! (docs/dremi-query-menu-mask-research-20261202.md, docs/charts/content-garden-node-model.md).

use std::sync::{Arc, Mutex};

use super::{EventVm, SharedWorkZone, WORK_STORE_LEN, WORK_ZONE_LEN};

/// One character session's event work store. The host keeps it and gives it to
/// each event with [`EventVm::set_event_work`]; clones share the store.
#[derive(Clone, Debug)]
pub struct EventWork(SharedWorkZone);

impl Default for EventWork {
    fn default() -> Self {
        Self(Arc::new(Mutex::new([0; WORK_STORE_LEN])))
    }
}

impl EventVm {
    /// Move this event into the session's store: its own Work_Zone replaces the
    /// one there, and the parameter extension and script words stay. Call it before the first
    /// entry runs and before a scene is attached, which shares the store.
    pub fn set_event_work(&mut self, work: &EventWork) {
        debug_assert!(self.scene.is_none(), "the scene shares the old store");
        let started = *self.work_zone.lock().unwrap();
        work.0.lock().unwrap()[..WORK_ZONE_LEN].copy_from_slice(&started[..WORK_ZONE_LEN]);
        self.work_zone = work.0.clone();
    }
}

#[cfg(test)]
mod tests {
    use super::super::{EVENT_PARAM_WORK_BASE, OP_END, PARAM_EXT_BASE, PARAM_EXT_STORE};
    use super::*;
    use ffxi_dat::event_dat::{EventBlock, ZONE_PLAYER_ACTOR};

    /// The extension slot that gates Dremi's Domain Invasion rows.
    const GATE_SLOT: usize = (0x171B - PARAM_EXT_BASE) as usize;

    fn read(vm: &EventVm, slot: usize) -> u32 {
        vm.work_zone.lock().unwrap()[slot]
    }

    #[test]
    fn a_later_event_reads_the_script_words_an_earlier_one_wrote() {
        // Operands at offsets 1, 3 and 5: the first and last script word and the one past them.
        let block = EventBlock {
            actor: ZONE_PLAYER_ACTOR,
            event_ids: vec![7],
            event_offsets: vec![0],
            references: vec![],
            event_data: vec![OP_END, 0x00, 0x11, 0x3F, 0x11, 0x40, 0x11],
        };
        let work = EventWork::default();
        let mut first = EventVm::start(&block, 7, 5, vec![]).unwrap();
        first.set_event_work(&work);
        first.setworkofs(1, 1 << 18, 0);
        first.setworkofs(3, 7, 0);
        first.setworkofs(5, 9, 0);
        drop(first);

        let mut second = EventVm::start(&block, 7, 5, vec![]).unwrap();
        second.set_event_work(&work);
        assert_eq!(second.getworkofs(1, 0), 1 << 18);
        assert_eq!(second.getworkofs(3, 0), 7);
        assert_eq!(second.getworkofs(5, 0), 0);
    }

    #[test]
    fn a_new_event_keeps_the_extension_and_clears_the_work_zone() {
        let block = EventBlock {
            actor: ZONE_PLAYER_ACTOR,
            event_ids: vec![7],
            event_offsets: vec![0],
            references: vec![],
            event_data: vec![OP_END],
        };
        let work = EventWork::default();
        let mut first = EventVm::start(&block, 7, 5, vec![11, 22, 33]).unwrap();
        first.set_event_work(&work);
        {
            let mut store = first.work_zone.lock().unwrap();
            store[PARAM_EXT_STORE + GATE_SLOT] = 1;
            store[0] = 254;
        }
        drop(first);

        let mut second = EventVm::start(&block, 7, 5, vec![44]).unwrap();
        second.set_event_work(&work);
        assert_eq!(read(&second, PARAM_EXT_STORE + GATE_SLOT), 1);
        assert_eq!(read(&second, 0), 0);
        assert_eq!(second.work_zone(EVENT_PARAM_WORK_BASE), 44);
        assert_eq!(second.work_zone(EVENT_PARAM_WORK_BASE + 1), 0);

        let mut other_session = EventVm::start(&block, 7, 5, vec![]).unwrap();
        other_session.set_event_work(&EventWork::default());
        assert_eq!(read(&other_session, PARAM_EXT_STORE + GATE_SLOT), 0);
    }
}
