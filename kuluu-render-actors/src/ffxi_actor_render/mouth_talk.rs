//! The talk mouth layer: while an event message is up, its speaker plays the clip named by the
//! actor's motion tag (event opcode 0xAE subs 3 and 4) on role 4. A line of `n` characters gives
//! `n / 20 + 1` starts, 142 routine frames (1/60 s) apart, and the first follows within 0.1 s. Dismissing the
//! line stops the mouth. Read from the reference's speak start and per-actor tick (0x10087df0,
//! 0x10087e80, 0x100ce0e0, pin 4cb22de1) and paired on zone 54 event 13
//! (docs/event-actors-draw-mouth-paired-implement-b978-w20-20261222.json).

use super::*;
use ffxi_actor::motion_queue::{MotionRequest, MotionRole, MotionStart};
use kuluu_render_core::frame_clock::SKELETON_FRAME_DIVISOR;
use std::hash::{Hash, Hasher};

/// The motion tag of an actor no 0xAE sub 3 or 4 wrote.
pub(super) const DEFAULT_MOUTH_TAG: [u8; 4] = *b"mou4";
/// The clip the reference plays when the model has none under the actor's tag.
const FALLBACK_CLIP: DatId = DatId(*b"mou6");
const ROLE: usize = 4;
const FALLBACK_ROLE: usize = 6;
const CHARS_PER_START: u32 = 20;
const START_GAP_FRAMES: f32 = 142.0;
/// The first start waits this many routine frames, so a motion tag the event wrote with the line
/// is applied before the clip is looked up.
const FIRST_START_FRAMES: f32 = 6.0;

/// The message an actor is speaking.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct SpokenLine {
    /// Differs between two messages that replace each other.
    pub(super) key: u64,
    /// The message text, with the rows of earlier messages it was appended to.
    pub(super) text: String,
}

/// Counts the mouth starts the current line still owes.
#[derive(Debug, Default)]
pub(super) struct MouthTalk {
    line: Option<u64>,
    text: String,
    starts_left: u32,
    until_next: f32,
}

impl MouthTalk {
    /// Takes the line the actor speaks now. Returns true when an earlier line ended, so its clip
    /// stops. A message appended to the open window counts only its own characters.
    pub(super) fn observe(&mut self, line: Option<SpokenLine>) -> bool {
        let key = line.as_ref().map(|line| line.key);
        if key == self.line {
            return false;
        }
        let ended = self.line.is_some();
        self.line = key;
        let text = line.map(|line| line.text);
        self.starts_left = text.as_deref().map_or(0, |text| {
            let newest = text
                .strip_prefix(self.text.as_str())
                .filter(|_| !self.text.is_empty())
                .and_then(|rest| rest.strip_prefix('\n'))
                .unwrap_or(text);
            u32::try_from(newest.chars().count()).unwrap_or(u32::MAX) / CHARS_PER_START + 1
        });
        self.text = text.unwrap_or_default();
        self.until_next = FIRST_START_FRAMES;
        ended
    }

    /// Steps the gap and answers whether a clip starts now. `elapsed_frames` counts pose frames
    /// (1/30 s).
    fn advance(&mut self, elapsed_frames: f32) -> bool {
        if self.starts_left == 0 {
            return false;
        }
        self.until_next -= elapsed_frames * SKELETON_FRAME_DIVISOR;
        if self.until_next >= 0.0 {
            return false;
        }
        self.starts_left -= 1;
        self.until_next = START_GAP_FRAMES;
        true
    }
}

fn mouth_request(role: usize, clip: Arc<SkeletonAnimation>, blend: (f32, f32)) -> MotionRequest {
    MotionRequest {
        role: MotionRole::try_from(role).expect("mouth role"),
        clip,
        start: MotionStart::KeyClock(0.0),
        loops: 1,
        speed: 1.0,
        incoming_duration: blend.0,
        outgoing_duration: blend.1,
        influence: 1.0,
        clock_limit: 0.0,
        ready: true,
    }
}

/// Stops the clip of an ended line.
pub(super) fn stop_mouth(actor: &mut FfxiRenderActor) {
    let Some(prepared) = actor.prepared_motion.as_mut() else {
        return;
    };
    for role in [ROLE, FALLBACK_ROLE] {
        prepared
            .queue
            .clear_role(MotionRole::try_from(role).expect("mouth role"));
    }
}

/// Registers a due mouth clip. A model with neither clip shows nothing.
pub(super) fn advance_mouth(actor: &mut FfxiRenderActor, elapsed_frames: f32) {
    if !actor.mouth.advance(elapsed_frames) {
        return;
    }
    let tag = DatId(actor.mouth_tag);
    let find = |id: DatId| actor.animations.iter().find(|clip| clip.id == id);
    let request = match (find(tag), find(FALLBACK_CLIP)) {
        (Some(clip), _) => mouth_request(ROLE, Arc::new(clip.clone()), (8.0, 1.0)),
        (None, Some(clip)) => mouth_request(FALLBACK_ROLE, Arc::new(clip.clone()), (16.0, 8.0)),
        (None, None) => return,
    };
    let Some(prepared) = actor.prepared_motion.as_mut() else {
        return;
    };
    if let Err(error) = prepared.queue.register(request) {
        tracing::warn!(world_id = actor.world_id, ?error, "mouth request rejected");
    }
}

/// The line `speaker` says in the open message.
fn spoken_line(dialog: &kuluu_snapshot::DialogState, speaker: u16) -> Option<SpokenLine> {
    if dialog.speaker_index != Some(speaker) || !dialog.choices.is_empty() || dialog.text_entry {
        return None;
    }
    let text = dialog.prompt.clone()?;
    let mut hasher = std::hash::DefaultHasher::new();
    (dialog.event_id, speaker, &text).hash(&mut hasher);
    Some(SpokenLine {
        key: hasher.finish(),
        text,
    })
}

/// Gives each actor the line it speaks and its motion tag. Opcode 0x7C's clear of the actor's
/// speech bit (`op_7c_cleared`) keeps the mouth shut, as the reference's tick does.
pub fn feed_event_mouth(
    state: Res<kuluu_render_core::snapshot::SceneState>,
    roots: Query<(
        &kuluu_render_core::components::WorldEntity,
        &FfxiRenderRoot,
        Option<&kuluu_render_core::components::EventActorFields>,
    )>,
    mut actors: Query<&mut FfxiRenderActor>,
) {
    let dialog = state.snapshot.dialog.as_ref();
    for (entity, root, fields) in &roots {
        let Ok(mut actor) = actors.get_mut(root.0) else {
            continue;
        };
        let muted = state
            .snapshot
            .event_actor_flags
            .iter()
            .any(|flags| flags.id == entity.id && flags.op_7c_cleared);
        let line = dialog
            .filter(|_| !muted && crate::scene::mount_actor_rider(entity.id).is_none())
            .and_then(|dialog| spoken_line(dialog, entity.act_index));
        let tag = fields
            .and_then(|fields| fields.motion_tag)
            .unwrap_or(DEFAULT_MOUTH_TAG);
        if actor.mouth_tag != tag {
            actor.mouth_tag = tag;
        }
        if actor.mouth.observe(line) {
            stop_mouth(&mut actor);
        }
    }
}

#[cfg(test)]
#[path = "mouth_talk_tests.rs"]
mod tests;
