/// Global event progression is independent of task occupancy.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum CompletionPhase {
    #[default]
    Running,
    Reset,
    Deferred,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct EventCompletion {
    pub active: bool,
    pub requested: bool,
    pub cancelled: bool,
    pub phase: CompletionPhase,
}

impl Default for EventCompletion {
    fn default() -> Self {
        Self {
            active: true,
            requested: false,
            cancelled: false,
            phase: CompletionPhase::Running,
        }
    }
}

impl EventCompletion {
    pub fn request(&mut self, cancelled: bool) {
        if !self.active {
            return;
        }
        self.requested = true;
        self.cancelled |= cancelled;
        if self.phase == CompletionPhase::Running {
            self.phase = CompletionPhase::Reset;
        }
    }

    pub fn ready(self) -> bool {
        self.active && self.requested && self.phase == CompletionPhase::Running
    }

    pub fn acknowledge(&mut self) -> bool {
        if !self.ready() {
            return false;
        }
        self.active = false;
        self.requested = false;
        self.phase = CompletionPhase::Running;
        true
    }
}
