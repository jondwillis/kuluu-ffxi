//! The host values a runner passes through to its VM.

use super::DialogRunner;

impl DialogRunner {
    /// Install event-data provider entry 67; see
    /// [`crate::vm::EventVm::set_event_data_entry_67`].
    pub fn set_event_data_entry_67(&mut self, value: Option<u32>) {
        self.vm.set_event_data_entry_67(value);
    }

    /// Install the Casting Time pane readout; see
    /// [`crate::vm::EventVm::set_casting_time_readout`].
    pub fn set_casting_time_readout(&mut self, readout: crate::CastingTimeReadout) {
        self.vm.set_casting_time_readout(readout);
    }
}
