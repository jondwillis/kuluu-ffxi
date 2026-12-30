//! The identity of the sign-in or profile the launcher works for, and the replies stamped with it.
//!
//! A launcher job runs on the runtime and answers frames later. A profile switch, the sign-in form
//! or another sign-in starts a new flow. A reply that an earlier flow asked for is then
//! [`FlowPoll::Stale`], and its receiver never sees the value.

use bevy::prelude::*;
use tokio::sync::oneshot;

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct LauncherFlow(u64);

impl LauncherFlow {
    /// Starts a new flow. Every reply still under way becomes stale.
    pub(super) fn begin(&mut self) {
        self.0 = self.0.wrapping_add(1);
    }

    /// A reply channel for a job of this flow.
    pub(super) fn channel<T>(self) -> (oneshot::Sender<T>, FlowReply<T>) {
        let (tx, rx) = oneshot::channel();
        (tx, FlowReply { flow: self, rx })
    }
}

/// The receiving end of one launcher job, with the flow that started it.
pub(super) struct FlowReply<T> {
    flow: LauncherFlow,
    rx: oneshot::Receiver<T>,
}

pub(super) enum FlowPoll<T> {
    Waiting,
    Ready(T),
    /// The job ended without an answer.
    Lost,
    /// Another flow has started since; the answer, if any, stays unread.
    Stale,
}

impl<T> FlowReply<T> {
    pub(super) fn poll(&mut self, current: LauncherFlow) -> FlowPoll<T> {
        if self.flow != current {
            return FlowPoll::Stale;
        }
        match self.rx.try_recv() {
            Ok(reply) => FlowPoll::Ready(reply),
            Err(oneshot::error::TryRecvError::Empty) => FlowPoll::Waiting,
            Err(oneshot::error::TryRecvError::Closed) => FlowPoll::Lost,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reply_reaches_only_the_flow_that_asked_for_it() {
        let mut flow = LauncherFlow::default();
        let (tx, mut earlier) = flow.channel();
        assert!(matches!(earlier.poll(flow), FlowPoll::Waiting));
        tx.send(7).unwrap();
        flow.begin();
        assert!(matches!(earlier.poll(flow), FlowPoll::Stale));

        let (tx, mut current) = flow.channel();
        tx.send(8).unwrap();
        assert!(matches!(current.poll(flow), FlowPoll::Ready(8)));
    }

    #[test]
    fn a_job_that_ends_without_an_answer_is_lost() {
        let flow = LauncherFlow::default();
        let (tx, mut reply) = flow.channel::<u8>();
        drop(tx);
        assert!(matches!(reply.poll(flow), FlowPoll::Lost));
    }
}
