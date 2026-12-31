//! The event cancel input of the runner's machine.

use super::DialogRunner;

impl DialogRunner {
    /// A fresh press of the event cancel input; see [`EventVm::press_cancel_input`](crate::vm::EventVm::press_cancel_input).
    /// The next [`Self::tick`] reads it after the actor pass.
    pub fn press_cancel_input(&mut self) {
        self.vm.press_cancel_input();
    }

    /// See [`EventVm::take_cancel_input_taken`](crate::vm::EventVm::take_cancel_input_taken).
    pub fn take_cancel_input_taken(&mut self) -> bool {
        self.vm.take_cancel_input_taken()
    }
}
