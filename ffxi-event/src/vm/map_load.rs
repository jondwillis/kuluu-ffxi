//! The MAPLOAD scene handoff, opcodes 0x34 and 0x35, and the actor-pass abort it raises.
//!
//! Specification: `docs/mapload-live-provider-observations-20261215.json`,
//! `docs/event-mapload-preparation-observations.json` section
//! `static_provider_qualification_20261215`, and
//! `docs/event-external-provider-observations.json` section `actor_pass_abort`.
//!
//! Each MAPLOAD takes three passes of its task on three consecutive updates.
//! One event-wide pass counter goes 0, 1, 300 and back to 0. The instruction
//! pointer stays on the opcode for passes 1 and 2 and moves 3 bytes after pass 3.
//! Pass 3 starts the scene that operand slot 1 selects. Every pass yields the
//! task and aborts the rest of the actor pass.
//!
//! The reference also reads an existing-context word in pass 3. No reachable
//! store in the pinned build writes it nonzero, and the live trace saw 0 on
//! every pass, so its retained-context branch is unreachable and Kuluu keeps
//! no word. The two opcodes therefore behave the same.
//!
//! Pass 1 releases the model and model attachments of every present actor.
//! Pass 3 resets the scene and the camera before the start. Each pass emits
//! one cue for this work, and the cue consumers own the state. Neither changes
//! the pass count or timing (`docs/mapload-fault-path-observations-20261216.json`
//! case 2, `docs/mapload-actor-attachment-map-20261216.json`).
//! Pass 3 also tells the host's model loader to load the actors' models again, which holds a
//! later 0x80 (see `model_load`).
//!
//! A scene resource that does not resolve still takes the same three passes and
//! advance (case 1). What the scene shows then is a render-side decision.

use super::{EventVm, ModelRequest, StepResult, OP_MAPLOAD};
use crate::cue::EventCue;

/// Bytes a MAPLOAD occupies: the opcode and one operand word.
pub(super) const MAPLOAD_SIZE: usize = 3;

/// The pass counter value that the second pass stores and the third pass reads.
pub(super) const MAPLOAD_FINAL_PASS: u16 = 300;

/// First scene selector of the high file-id block.
const SCENE_HIGH_BLOCK_MIN: u16 = 600;
const SCENE_FILE_LOW_OFFSET: u32 = 100;
const SCENE_FILE_HIGH_OFFSET: u32 = 83_191;

/// Whether the canonical scheduler finishes the current actor pass.
///
/// An abort is not a task outcome. The task that raised it only yields. The
/// scheduler skips the later actors, the post-actor cancellation checks and
/// completion submission for this pass. Pending cancellations and a pending
/// completion request stay for a later pass. The owner clears the marker when
/// the next pass starts.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(super) enum ActorPass {
    #[default]
    Continue,
    Aborted,
}

/// The DAT file id that the reference scene start looks up for a scene selector.
///
/// For a selector below 256 this is the zone model file, zone plus 100.
pub(super) fn scene_resource_file_id(selector: u16) -> u32 {
    let offset = if selector < SCENE_HIGH_BLOCK_MIN {
        SCENE_FILE_LOW_OFFSET
    } else {
        SCENE_FILE_HIGH_OFFSET
    };
    u32::from(selector) + offset
}

impl EventVm {
    /// One handler pass of 0x34 or 0x35. Every pass yields this task and aborts the actor pass.
    pub(super) fn map_load_pass(&mut self, op: u8) -> StepResult {
        let pass = {
            let mut signals = self.event_signals.lock().unwrap();
            let pass = signals.map_load_passes;
            signals.map_load_passes = match pass {
                0 => 1,
                MAPLOAD_FINAL_PASS => 0,
                _ => MAPLOAD_FINAL_PASS,
            };
            signals.actor_pass = ActorPass::Aborted;
            pass
        };
        tracing::trace!(
            target: "event_trace",
            op = format!("0x{op:02X}"),
            counter = pass,
            exec_pointer = self.exec_pointer,
            "map load pass"
        );
        if pass == 0 {
            self.cues.push(EventCue::ActorAttachmentsReleased);
        }
        if pass == MAPLOAD_FINAL_PASS {
            self.cues.push(EventCue::SceneReset);
            let map = self.getworkofs(1, 0) as u16;
            tracing::debug!(
                keep = op != OP_MAPLOAD,
                map,
                file_id = scene_resource_file_id(map),
                "event scene start"
            );
            self.cues.push(EventCue::SceneMapLoad { map });
            self.request_model(ModelRequest::MapLoadRebuild);
            self.exec_pointer += MAPLOAD_SIZE;
        }
        self.update_yielded = true;
        StepResult::Waiting
    }

    /// The pass counter that 0x34 and 0x35 share across every task of the event.
    #[cfg(test)]
    pub(super) fn map_load_passes(&self) -> u16 {
        self.event_signals.lock().unwrap().map_load_passes
    }

    /// Whether the actor pass that just ran was aborted.
    pub(super) fn actor_pass_aborted(&self) -> bool {
        self.event_signals.lock().unwrap().actor_pass == ActorPass::Aborted
    }

    /// Start a new actor pass with no abort.
    pub(super) fn clear_actor_pass_abort(&mut self) {
        self.event_signals.lock().unwrap().actor_pass = ActorPass::Continue;
    }
}

#[cfg(test)]
mod tests;
