//! The loader that answers the event VM's 0x5B and 0x66 motion loads and the
//! motion files of a 0x6E emote.
//!
//! Reference observation (docs/event-wait-arm-after-scheduler-20261215.json
//! cold_talk.loader_wait and its replication_mini): an event motion file that
//! is not resident when requested in loader update N becomes usable in update
//! N+3. All files of one request resolve in the same update. The count held
//! at 30 fps and at 15 fps, with the DATs cold or hot in the OS page cache,
//! so it counts loader updates and never wall time. Rezone and login drop the
//! event motion files, so the first talk after either loads them again.
//!
//! An emote motion file is a loader resource too, keyed by its file id
//! (docs/event-758-emote-wait-cause-implement-d433-w67-20261225.json).

use std::collections::{HashMap, HashSet};

use ffxi_event::{ExtSchedulerMotion, MotionResidency};

/// Loader updates from the update that requests a motion to the update in
/// which it is usable.
const REQUEST_TO_RESIDENT_UPDATES: u64 = 3;

/// Which event motion resources are resident, and when each pending one
/// arrives. The session owns it across events: a later talk in the same zone
/// finds the files of an earlier one resident.
#[derive(Debug, Default)]
pub(crate) struct EventMotionLoader {
    /// The current loader update. The session's event tick starts each one.
    update: u64,
    resident: HashSet<ExtSchedulerMotion>,
    /// Requested motions and the update each request arrived in.
    pending: HashMap<ExtSchedulerMotion, u64>,
}

impl EventMotionLoader {
    /// Start the next loader update. Requests that are three updates old
    /// become resident before this update's event pass reads them.
    pub(crate) fn begin_update(&mut self) {
        self.update += 1;
        let update = self.update;
        let resident = &mut self.resident;
        self.pending.retain(|&motion, &mut requested| {
            let ready = update >= requested + REQUEST_TO_RESIDENT_UPDATES;
            if ready {
                resident.insert(motion);
            }
            !ready
        });
    }

    /// Queue the motions an event pass found not resident. A motion that is
    /// already pending keeps the update of its first request.
    pub(crate) fn request(&mut self, motions: impl IntoIterator<Item = ExtSchedulerMotion>) {
        for motion in motions {
            if !self.resident.contains(&motion) {
                self.pending.entry(motion).or_insert(self.update);
            }
        }
    }

    /// Whether `motion` is usable in the current update.
    pub(crate) fn is_resident(&self, motion: ExtSchedulerMotion) -> bool {
        self.resident.contains(&motion)
    }

    /// The residency the next event pass reads.
    pub(crate) fn residency(&self) -> MotionResidency {
        MotionResidency::Resident(self.resident.clone())
    }

    /// A zone change or login drops every event motion file, loaded or pending.
    pub(crate) fn drop_all(&mut self) {
        self.resident.clear();
        self.pending.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffxi_dat::event_dat::EventBlock;
    use ffxi_event::{EventVm, StepResult};

    const OP_END: u8 = 0x00;
    const OP_LOADEXTSCHEDULER: u8 = 0x5B;
    const OP_LOADEXTSCHEDULER2: u8 = 0x66;
    const OP_WAIT: u8 = 0x1C;
    /// The operand that names the event entity, which resolves to the speaker.
    const LOOKUP_EVENT_ENTITY: u32 = 0x7FFF_FFF8;
    /// The speaker target index the test events start with.
    const SPEAKER: u16 = 5;
    /// One loader update at the reference's 30 fps pacing.
    const UPDATE_SECS: f32 = 1.0 / 30.0;

    /// An event whose selected entry runs one load with a real key, then ends.
    /// With `after_wait`, a zero-length 0x1C runs first: its expiry ends the
    /// update at the load, as event 821's 0x1C at 47953 does before its 0x66.
    /// The file or package operand reads reference 0, which holds `operand`.
    /// The speaker's entity Type is 1, which both opcodes accept.
    /// Returns the VM and the load's offset.
    fn load_event(op: u8, operand: u32, after_wait: bool) -> (EventVm, usize) {
        let mut data = vec![OP_END];
        if after_wait {
            data.extend([OP_WAIT, 0x01, 0x80]);
        }
        let load_at = data.len();
        data.extend([op, 0x00, 0x80]);
        data.extend_from_slice(&LOOKUP_EVENT_ENTITY.to_le_bytes());
        data.extend_from_slice(&LOOKUP_EVENT_ENTITY.to_le_bytes());
        data.extend_from_slice(b"abcd");
        data.push(OP_END);
        let block = EventBlock {
            actor: ffxi_dat::event_dat::ZONE_PLAYER_ACTOR,
            event_ids: vec![0, 7],
            event_offsets: vec![0, 1],
            references: vec![operand, 0],
            event_data: data,
        };
        let mut vm = EventVm::start(&block, 7, SPEAKER, vec![]).expect("event 7 starts");
        vm.set_actor_types(&HashMap::from([(u32::from(SPEAKER), 1)]));
        (vm, load_at)
    }

    /// Run loader updates as the session's event tick does until the VM
    /// passes the load. Returns the updates that ended with the VM at the
    /// load: the frames the op is visible, from the update that reaches it.
    fn hold_updates(event: (EventVm, usize), loader: &mut EventMotionLoader) -> u32 {
        let (mut vm, load_at) = event;
        let mut held = 0;
        for _ in 0..12 {
            loader.begin_update();
            vm.set_motion_residency(loader.residency());
            vm.tick(UPDATE_SECS);
            let result = vm.step();
            loader.request(vm.take_motion_requests());
            if vm.exec_pointer() > load_at {
                assert_eq!(result, StepResult::Waiting, "the advancing update yields");
                return held;
            }
            if vm.exec_pointer() == load_at {
                held += 1;
            }
        }
        panic!("the load never became resident");
    }

    /// The 0x5B runs in the update that reaches it and requests its file.
    /// The file is resident three updates later, so the op is visible for
    /// three updates.
    #[test]
    fn a_cold_0x5b_holds_three_updates() {
        let mut loader = EventMotionLoader::default();
        let event = load_event(OP_LOADEXTSCHEDULER, 5, false);
        assert_eq!(hold_updates(event, &mut loader), 3);
    }

    /// Event 821 reaches its 0x66 through a 0x1C expiry, which ends that
    /// update at the op. The request follows one update later, so the op is
    /// visible for four updates.
    #[test]
    fn a_cold_0x66_holds_four_updates() {
        let mut loader = EventMotionLoader::default();
        let event = load_event(OP_LOADEXTSCHEDULER2, 20, true);
        assert_eq!(hold_updates(event, &mut loader), 4);
    }

    /// A second talk in the same zone finds the files resident. The 0x5B
    /// advances in the update that reaches it; the 0x66 shows only for the
    /// update of the 0x1C expiry.
    #[test]
    fn warm_loads_hold_only_the_update_that_reaches_them() {
        let mut loader = EventMotionLoader::default();
        hold_updates(load_event(OP_LOADEXTSCHEDULER, 5, false), &mut loader);
        hold_updates(load_event(OP_LOADEXTSCHEDULER2, 20, true), &mut loader);
        let event = load_event(OP_LOADEXTSCHEDULER, 5, false);
        assert_eq!(hold_updates(event, &mut loader), 0);
        let event = load_event(OP_LOADEXTSCHEDULER2, 20, true);
        assert_eq!(hold_updates(event, &mut loader), 1);
    }

    #[test]
    fn a_rezone_makes_the_files_cold_again() {
        let mut loader = EventMotionLoader::default();
        hold_updates(load_event(OP_LOADEXTSCHEDULER, 5, false), &mut loader);
        hold_updates(load_event(OP_LOADEXTSCHEDULER2, 20, true), &mut loader);
        loader.drop_all();
        let event = load_event(OP_LOADEXTSCHEDULER, 5, false);
        assert_eq!(hold_updates(event, &mut loader), 3);
        let event = load_event(OP_LOADEXTSCHEDULER2, 20, true);
        assert_eq!(hold_updates(event, &mut loader), 4);
    }

    /// The motion cue leaves in the update the load advances, not when the
    /// request goes out: the action starts on the loaded motion.
    #[test]
    fn the_motion_cue_waits_for_residency() {
        let mut loader = EventMotionLoader::default();
        let (mut vm, _) = load_event(OP_LOADEXTSCHEDULER, 5, false);
        let mut cue_update = None;
        for update in 0..6 {
            loader.begin_update();
            vm.set_motion_residency(loader.residency());
            vm.step();
            loader.request(vm.take_motion_requests());
            let cues = vm.take_cues();
            if cues
                .iter()
                .any(|cue| matches!(cue, ffxi_event::EventCue::ExtScheduler { .. }))
            {
                cue_update.get_or_insert(update);
            }
        }
        assert_eq!(cue_update, Some(3));
    }

    /// A load that a rezone interrupts starts over from the new request.
    #[test]
    fn a_rezone_drops_pending_requests() {
        let motion = ExtSchedulerMotion::Event(ffxi_event::event_motion_dat_id(5));
        let mut loader = EventMotionLoader::default();
        loader.begin_update();
        loader.request([motion]);
        loader.begin_update();
        loader.drop_all();
        loader.begin_update();
        loader.request([motion]);
        for _ in 0..2 {
            loader.begin_update();
            assert_eq!(
                loader.residency(),
                MotionResidency::Resident(HashSet::new())
            );
        }
        loader.begin_update();
        assert_eq!(
            loader.residency(),
            MotionResidency::Resident(HashSet::from([motion]))
        );
    }
}
