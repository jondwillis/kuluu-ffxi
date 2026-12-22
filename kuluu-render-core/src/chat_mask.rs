//! The Config > Chat Language Filter mask on received chat lines
//! (docs/chat-language-filter-gate-observations-20261203-w51.json).
//!
//! The mask is applied when a line is admitted to the log, so switching the
//! filter changes only lines that arrive afterwards. The player's own lines are
//! not judged.

use std::sync::Arc;

use bevy::prelude::*;
use ffxi_dat::word_mask::WordMask;
use kuluu_snapshot::{ChatChannel, ChatLine};

/// The dictionary that masks new lines; empty while the filter is OFF or the
/// install has no dictionary.
#[derive(Resource, Debug, Default, Clone)]
pub struct ChatWordMask(pub Option<Arc<WordMask>>);

/// `line` with its body masked, or `None` when it stays as it is. Chat lines
/// keep the sender apart from the body, so the name is never masked; a server
/// line without a speaker is masked whole. Server system and table lines stay.
pub fn masked_line(mask: &WordMask, line: &ChatLine) -> Option<ChatLine> {
    let judged = match line.channel {
        ChatChannel::Say
        | ChatChannel::Shout
        | ChatChannel::Tell
        | ChatChannel::Party
        | ChatChannel::Linkshell
        | ChatChannel::Linkshell2
        | ChatChannel::Yell
        | ChatChannel::Unity
        | ChatChannel::AssistJ
        | ChatChannel::AssistE => true,
        // A canned emote has no sender and holds the caster's name.
        ChatChannel::Emote => !line.sender.is_empty(),
        _ => false,
    };
    if !judged {
        return None;
    }
    let text = mask.mask(&line.text);
    let mut spans = line.spans.clone();
    let mut spans_changed = false;
    for span in &mut spans {
        if let Some(masked) = mask.mask(&span.text) {
            span.text = masked;
            spans_changed = true;
        }
    }
    if text.is_none() && !spans_changed {
        return None;
    }
    let mut masked = line.clone();
    if let Some(text) = text {
        masked.text = text;
    }
    masked.spans = spans;
    Some(masked)
}

#[cfg(test)]
mod tests;
