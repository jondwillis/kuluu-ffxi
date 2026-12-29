//! Focus-less GUI driving bridge (kuluu-0pof). The agent socket is a command
//! *source* into the session; it cannot otherwise reach the Bevy-side input
//! path (`view_native::input::dispatch_movement_system`) where WASD movement and
//! re-grounding live. This shared handle is written by the socket command
//! decoder ([`crate::agent_codec`]) and read by the GUI each frame, so a remote
//! driver can inject movement input and trigger `//debug heights` without OS
//! keystrokes.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;

pub type SharedDebugControl = Arc<Mutex<DebugControl>>;

#[derive(Default)]
pub struct DebugControl {
    drive: Option<DebugDrive>,
    heights_seq: u64,
    screenshot: Option<PathBuf>,
    screenshot_seq: u64,
    census_seq: u64,
    census_filter: Option<[u8; 4]>,
    census_reply: Option<ParticleCensusReply>,
    target_seq: u64,
    target_request: Option<TargetSelector>,
    target_reply: Option<TargetSelectOutcome>,
    motion_trace: crate::motion_trace::MotionTraceRecorder,
}

/// The actor a `select_target` request names.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TargetSelector {
    /// The server id (UniqueNo).
    Id(u32),
    /// The zone index (ActIndex).
    Index(u16),
}

/// The actor the window host made the target.
///
/// It serializes as `{"type":"target_selected",...}`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename = "target_selected")]
pub struct SelectedTarget {
    pub id: u32,
    pub act_index: u16,
}

/// The window host's answer: the selected actor, or why the target is unchanged.
pub type TargetSelectOutcome = Result<SelectedTarget, String>;

/// The window host's answer to one `particle_census` socket command.
///
/// It serializes as `{"type":"particle_census",...}`. Positions are in the FFXI
/// frame, so they compare directly with `!pos` values and the reference census.
#[derive(Clone, Debug, Default, Serialize)]
#[serde(tag = "type", rename = "particle_census")]
pub struct ParticleCensusReply {
    /// The request sequence number this reply answers.
    pub seq: u64,
    /// The Bevy frame count when the window host read the simulator.
    pub frame: u32,
    pub generators: Vec<ParticleCensusRow>,
}

/// Live generators that share one kind, directory and four-char id.
#[derive(Clone, Debug, Default, Serialize)]
pub struct ParticleCensusRow {
    pub id: String,
    /// The parent directory id, or `None` when the spawn site records none.
    pub directory: Option<String>,
    /// `zone`, `routine`, `actor` or `unlabelled`.
    pub kind: String,
    pub instances: usize,
    /// Instances that are neither stopped nor culled by camera distance.
    pub emitting: usize,
    pub live_particles: usize,
    pub first_particle_world: Option<[f32; 3]>,
    /// The first particle relative to its generator origin.
    pub first_particle_local: Option<[f32; 3]>,
    pub origin: [f32; 3],
}

#[derive(Clone, Copy)]
struct DebugDrive {
    forward: i32,
    strafe: i32,
    until: Instant,
}

impl DebugControl {
    pub fn new_shared() -> SharedDebugControl {
        Arc::new(Mutex::new(Self::default()))
    }

    /// Hold a simulated movement input for `duration_ms`. `forward`/`strafe` are
    /// the same {-1,0,1} axes `resolve_move_inputs` produces from held keys.
    pub fn set_drive(&mut self, forward: i32, strafe: i32, duration_ms: u64) {
        self.drive = Some(DebugDrive {
            forward: forward.clamp(-1, 1),
            strafe: strafe.clamp(-1, 1),
            until: Instant::now() + Duration::from_millis(duration_ms),
        });
    }

    /// Live movement override, or `None` once the hold expires.
    pub fn active_drive(&self, now: Instant) -> Option<(i32, i32)> {
        self.drive
            .filter(|d| now < d.until)
            .map(|d| (d.forward, d.strafe))
    }

    pub fn request_heights(&mut self) {
        self.heights_seq = self.heights_seq.wrapping_add(1);
    }

    pub fn heights_seq(&self) -> u64 {
        self.heights_seq
    }

    /// Capture goes through Bevy's render-target readback, so it needs neither
    /// window focus nor Screen Recording permission — unlike `screencapture`,
    /// which reads the window-server backing store and hands back a stale frame
    /// for an occluded window. `None` leaves the default naming to the GUI side,
    /// which owns the counter the `//screenshot` command already uses.
    pub fn request_screenshot(&mut self, path: Option<PathBuf>) {
        self.screenshot = path;
        self.screenshot_seq = self.screenshot_seq.wrapping_add(1);
    }

    pub fn screenshot_seq(&self) -> u64 {
        self.screenshot_seq
    }

    pub fn screenshot_path(&self) -> Option<PathBuf> {
        self.screenshot.clone()
    }

    /// Ask the window host for a particle census. Returns the sequence number
    /// that [`Self::take_particle_census`] matches. A newer request replaces an
    /// unanswered one.
    pub fn request_particle_census(&mut self, filter: Option<[u8; 4]>) -> u64 {
        self.census_seq = self.census_seq.wrapping_add(1);
        self.census_filter = filter;
        self.census_reply = None;
        self.census_seq
    }

    /// The latest census request: its sequence number and its id filter.
    pub fn particle_census_request(&self) -> (u64, Option<[u8; 4]>) {
        (self.census_seq, self.census_filter)
    }

    /// Store the window host's answer. A reply for a superseded request is dropped.
    pub fn post_particle_census(&mut self, reply: ParticleCensusReply) {
        if reply.seq == self.census_seq {
            self.census_reply = Some(reply);
        }
    }

    /// Ask the window host to select an actor. Returns the sequence number that
    /// [`Self::take_target_reply`] matches. A newer request replaces an unanswered one.
    pub fn request_target(&mut self, selector: TargetSelector) -> u64 {
        self.target_seq = self.target_seq.wrapping_add(1);
        self.target_request = Some(selector);
        self.target_reply = None;
        self.target_seq
    }

    /// Take the unhandled selection request and its sequence number.
    pub fn take_target_request(&mut self) -> Option<(u64, TargetSelector)> {
        let selector = self.target_request.take()?;
        Some((self.target_seq, selector))
    }

    /// Store the window host's answer. A reply for a superseded request is dropped.
    pub fn post_target_reply(&mut self, seq: u64, outcome: TargetSelectOutcome) {
        if seq == self.target_seq {
            self.target_reply = Some(outcome);
        }
    }

    /// Take the answer to request `seq`, once the window host has posted it.
    pub fn take_target_reply(&mut self, seq: u64) -> Option<TargetSelectOutcome> {
        if seq == self.target_seq {
            self.target_reply.take()
        } else {
            None
        }
    }

    /// Withdraw request `seq`, so a window host that answers late does not select.
    pub fn cancel_target_request(&mut self, seq: u64) {
        if seq == self.target_seq {
            self.target_request = None;
        }
    }

    /// The `motion_trace` buffer. The window host pushes samples and the socket decoder reads them.
    pub fn motion_trace(&mut self) -> &mut crate::motion_trace::MotionTraceRecorder {
        &mut self.motion_trace
    }

    /// Take the answer to request `seq`, once the window host has posted it.
    pub fn take_particle_census(&mut self, seq: u64) -> Option<ParticleCensusReply> {
        if self.census_reply.as_ref().is_some_and(|r| r.seq == seq) {
            self.census_reply.take()
        } else {
            None
        }
    }
}
