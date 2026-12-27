//! Which position proxies reach which stages of a flattened routine.
//!
//! In the reference every routine that a link starts has its own caster and target slots, and a
//! proxy stage changes only the slots of its own routine. The flatten puts all of them on one
//! timeline, so each stage carries the number of the call it came from
//! ([`SchedulerStage::routine_call`]) and a proxy covers the stages with its number
//! (docs/scheduler-position-proxy-stages-implement-d433-w189-20261226.json `child_routines`).

use ffxi_dat::scheduler::{ProxySide, SchedulerStage, StageKind};

/// The links that copy the caller's slots as they are, proxies included. Link 0x03 passes the
/// real actors, so its child starts without a proxy.
const LINKS_THAT_PASS_PROXIES: [u8; 3] = [0x3B, 0x3C, 0x57];

#[derive(Debug, Clone, Copy, Default)]
pub(super) struct ProxyScope {
    call: u32,
    caster_proxied: bool,
    target_proxied: bool,
}

impl ProxyScope {
    pub(super) fn of_call(call: u32) -> Self {
        Self {
            call,
            ..Self::default()
        }
    }

    /// The scope of a child that link opcode `link` starts, `call` its own number. A child that
    /// gets a proxy from its caller shares the caller's scope.
    pub(super) fn of_child(self, link: u8, call: u32) -> Self {
        let proxied = self.caster_proxied || self.target_proxied;
        if proxied && LINKS_THAT_PASS_PROXIES.contains(&link) {
            self
        } else {
            Self::of_call(call)
        }
    }

    /// Numbers `stage` and takes note of a proxy it starts or ends.
    pub(super) fn stamp(&mut self, stage: &mut SchedulerStage) {
        stage.routine_call = self.call;
        let (side, proxied) = match stage.kind {
            StageKind::PositionProxy { side, .. } => (side, true),
            StageKind::PositionProxyEnd { side } => (side, false),
            _ => return,
        };
        match side {
            ProxySide::Caster => self.caster_proxied = proxied,
            ProxySide::Target => self.target_proxied = proxied,
        }
    }
}

#[cfg(test)]
#[path = "proxy_scope_tests.rs"]
mod tests;
