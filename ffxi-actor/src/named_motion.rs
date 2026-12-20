//! Named motion routing over ordered resource snapshots and an exclusive queue owner.

use std::sync::Arc;

use ffxi_dat::{datid::DatId, skel_anim::SkeletonAnimation};

use crate::motion_queue::{
    MotionNodeId, MotionQueue, MotionRequest, MotionRole, MotionStart, QueueError,
};

/// Resource acquisition resolves suffix roles before publishing this snapshot.
pub struct MotionResource {
    pub clip: Arc<SkeletonAnimation>,
    pub role: MotionRole,
}

#[derive(Clone, Copy)]
pub struct MotionDirectory<'a> {
    pub resources: &'a [MotionResource],
}

/// Directories are finite and ordered child first, followed by their ancestors.
/// The provider owns traversal, cycle detection, readiness and snapshot lifetime.
#[derive(Clone, Copy)]
pub struct MotionSource<'a> {
    pub ready: bool,
    pub directories: &'a [MotionDirectory<'a>],
}

#[derive(Default)]
pub struct NamedMotionSources<'a> {
    pub primary: Option<MotionSource<'a>>,
    pub locals: &'a [MotionSource<'a>],
    pub fallback: Option<MotionSource<'a>>,
    pub explicit: Option<MotionSource<'a>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MotionFallback {
    None,
    PrimaryThenFallback,
    FallbackOnly,
}

/// Semantic admission gates, independent of packet fields and guest actor categories.
#[derive(Debug, Clone, Copy)]
pub struct NamedMotionPolicy {
    pub prefer_primary: bool,
    pub question_mark_primary: bool,
    pub after_locals: MotionFallback,
    pub waist_allowed: bool,
}

impl Default for NamedMotionPolicy {
    fn default() -> Self {
        Self {
            prefer_primary: false,
            question_mark_primary: false,
            after_locals: MotionFallback::FallbackOnly,
            waist_allowed: true,
        }
    }
}

pub struct NamedMotionRequest {
    pub name: DatId,
    /// Values below five use resource roles; five and six override those roles.
    pub role: i32,
    pub start: MotionStart,
    pub loops: i32,
    pub speed: f32,
    pub incoming_duration: f32,
    pub outgoing_duration: f32,
    pub influence: f32,
    pub clock_limit: f32,
    /// The part of each resolved clip to play. `Whole` leaves `start` and `clock_limit` alone;
    /// a half replaces both with that half's key clocks, so the node finishes at the half's end.
    pub clip_range: ffxi_dat::scheduler::MotionClipRange,
}

impl NamedMotionRequest {
    pub fn new(name: DatId) -> Self {
        Self {
            name,
            role: 0,
            start: MotionStart::KeyClock(0.0),
            loops: 0,
            speed: 1.0,
            incoming_duration: 1.0,
            outgoing_duration: 1.0,
            influence: 1.0,
            clock_limit: 0.0,
            clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
        }
    }
}

/// Registration can be unavailable without changing whether a resource role was attempted.
/// Body-start notification follows registration attempts, including failed allocation.
/// Adapters preserve exclusive queue ownership during callbacks.
pub trait NamedMotionTarget {
    fn completed_body_roles(&self) -> u8;
    fn model_available(&self) -> bool;
    fn body_started(&mut self);
    fn register(&mut self, request: MotionRequest) -> Result<Option<MotionNodeId>, QueueError>;
    fn clear_role(&mut self, role: MotionRole);
}

impl NamedMotionTarget for MotionQueue {
    fn completed_body_roles(&self) -> u8 {
        (0..3).fold(0, |mask, index| {
            let role = MotionRole::try_from(index).expect("body role");
            mask | (u8::from(self.nodes(role).any(|node| node.remaining_loops < 0)) << index)
        })
    }
    fn model_available(&self) -> bool {
        true
    }
    fn body_started(&mut self) {}
    fn register(&mut self, mut request: MotionRequest) -> Result<Option<MotionNodeId>, QueueError> {
        if matches!(request.start, MotionStart::Aligned) && self.nodes(request.role).len() == 0 {
            if request.speed < 0.0 || request.clock_limit > 0.0 {
                return Err(QueueError::UnsupportedAlignment);
            }
            request.start = MotionStart::KeyClock(0.0);
        }
        MotionQueue::register(self, request).map(Some)
    }
    fn clear_role(&mut self, role: MotionRole) {
        MotionQueue::clear_role(self, role);
    }
}

#[derive(Debug, Default)]
pub struct NamedMotionOutcome {
    pub attempted_roles: u8,
    pub pending_local: bool,
    /// Admission notification, including failed allocations; distinct from queue node events.
    pub body_started: bool,
    pub registered: Vec<MotionNodeId>,
    pub errors: Vec<(MotionRole, QueueError)>,
}

impl NamedMotionOutcome {
    /// This flag describes unresolved admission, rather than allocation success.
    pub fn return_flag(&self) -> bool {
        self.pending_local || self.attempted_roles == 0
    }
}

/// Applies one call without caching prior requests or sharing duplicate-role bookkeeping.
/// A pending local source preserves earlier mutations and suppresses completed-body release.
pub fn route_named_motion(
    target: &mut impl NamedMotionTarget,
    request: &NamedMotionRequest,
    sources: &NamedMotionSources<'_>,
    policy: NamedMotionPolicy,
) -> NamedMotionOutcome {
    let completed = target.completed_body_roles();
    let mut outcome = NamedMotionOutcome::default();
    let early =
        policy.prefer_primary || (request.name.is_parameterized() && policy.question_mark_primary);
    let handled = early
        && if let Some(source) = sources.explicit {
            select_source(target, request, source, policy, &mut outcome)
        } else {
            select_ready(target, request, sources.primary, policy, &mut outcome)
        };
    if !handled {
        for source in sources.locals {
            if !source.ready {
                outcome.pending_local = true;
                return outcome;
            }
            select_source(target, request, *source, policy, &mut outcome);
        }
        let primary_handled = policy.after_locals == MotionFallback::PrimaryThenFallback
            && select_ready(target, request, sources.primary, policy, &mut outcome);
        if !primary_handled && policy.after_locals != MotionFallback::None {
            select_ready(target, request, sources.fallback, policy, &mut outcome);
        }
    }
    if outcome.attempted_roles & 1 != 0 {
        for index in 0..3 {
            if completed & !outcome.attempted_roles & (1 << index) != 0 {
                target.clear_role(MotionRole::try_from(index).expect("body role"));
            }
        }
    }
    outcome
}

fn select_ready(
    target: &mut impl NamedMotionTarget,
    request: &NamedMotionRequest,
    source: Option<MotionSource<'_>>,
    policy: NamedMotionPolicy,
    outcome: &mut NamedMotionOutcome,
) -> bool {
    source.is_some_and(|source| {
        source.ready && select_source(target, request, source, policy, outcome)
    })
}

fn select_source(
    target: &mut impl NamedMotionTarget,
    request: &NamedMotionRequest,
    source: MotionSource<'_>,
    policy: NamedMotionPolicy,
    outcome: &mut NamedMotionOutcome,
) -> bool {
    let before = outcome.attempted_roles;
    let jump = request.name.0 == *b"jmp*";
    for directory in source.directories {
        for resource in directory.resources {
            if resource.clip.id.0[..3] != request.name.0[..3] {
                continue;
            }
            admit(target, request, resource, policy, outcome, false);
        }
    }
    // The second lookup starts where the completed ancestry walk left the source cursor.
    if jump {
        if let Some(directory) = source.directories.last() {
            for resource in directory.resources {
                if resource.clip.id.0 == *b"run1" {
                    admit(target, request, resource, policy, outcome, true);
                }
            }
        }
    }
    outcome.attempted_roles != before
}

fn admit(
    target: &mut impl NamedMotionTarget,
    request: &NamedMotionRequest,
    resource: &MotionResource,
    policy: NamedMotionPolicy,
    outcome: &mut NamedMotionOutcome,
    jump_run: bool,
) {
    let role = if request.role < 5 {
        resource.role
    } else if let Ok(role) = MotionRole::try_from(request.role as usize) {
        role
    } else {
        return;
    };
    if (jump_run && role.index() != 1)
        || (!jump_run && request.name.0 == *b"jmp*" && role.index() == 1)
        || (role.index() == 2 && !policy.waist_allowed)
    {
        return;
    }
    let bit = 1 << role.index();
    if outcome.attempted_roles & bit != 0 {
        return;
    }
    outcome.attempted_roles |= bit;
    if !target.model_available() {
        return;
    }
    let (start, clock_limit) =
        match crate::animation::clip_range_bounds(&resource.clip, request.clip_range) {
            Some((first, last)) => {
                let key_duration = resource.clip.key_frame_duration;
                (
                    MotionStart::KeyClock(first * key_duration),
                    last * key_duration,
                )
            }
            None => (request.start, request.clock_limit),
        };
    let resolved = MotionRequest {
        role,
        clip: Arc::clone(&resource.clip),
        start,
        loops: request.loops,
        speed: request.speed * if jump_run { 0.4 } else { 1.0 },
        incoming_duration: request.incoming_duration,
        outgoing_duration: request.outgoing_duration,
        influence: request.influence,
        clock_limit,
        ready: true,
    };
    match target.register(resolved) {
        Ok(Some(node)) => outcome.registered.push(node),
        Ok(None) => {}
        Err(error) => outcome.errors.push((role, error)),
    }
    if role.index() == 0 {
        outcome.body_started = true;
        target.body_started();
    }
}

#[cfg(test)]
mod tests;
