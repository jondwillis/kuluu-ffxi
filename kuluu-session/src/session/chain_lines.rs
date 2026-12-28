//! The "Skillchain: ..." battle lines, which wait for their chain effect.
//!
//! The reference prints a chain's line about 1.0 to 1.2 s after the weapon skill's own line, about
//! when the chain effect runs
//! (docs/skillchain-menu-paired-observations-survey-b64a-w105-20261227.json). The viewer reports
//! the closer's routine reaching its additional-effect stage; a line no report claims is printed
//! after [`STAGE_FALLBACK`]. The held lines drop with the zone connection that owns them.

use std::time::{Duration, Instant};

use super::{combat_popups::is_skillchain, EventSender};
use crate::state::{AgentEvent, ChatLine};

/// How long a line waits for a session that runs no viewer, or a closer the viewer does not draw.
const STAGE_FALLBACK: Duration = Duration::from_secs(8);

struct HeldLine {
    actor_id: u32,
    deadline: Instant,
    line: ChatLine,
}

#[derive(Default)]
pub(super) struct ChainLines {
    held: Vec<HeldLine>,
}

impl ChainLines {
    /// Keeps a chain's line back and returns every other line to the caller.
    pub(super) fn hold(&mut self, line: ChatLine, now: Instant) -> Option<ChatLine> {
        let meta = line.battle;
        let actor_id = match meta {
            Some(meta)
                if meta.slot == kuluu_snapshot::BattleResultSlot::AdditionalEffect
                    && is_skillchain(meta.message_id) =>
            {
                meta.source_id
            }
            _ => return Some(line),
        };
        self.held.push(HeldLine {
            actor_id,
            deadline: now + STAGE_FALLBACK,
            line,
        });
        None
    }

    /// The chain effect of `actor_id` runs: its lines print, in the order they arrived.
    pub(super) fn stage_reached(&mut self, actor_id: u32, tx: &EventSender) {
        self.release(tx, |held| held.actor_id == actor_id);
    }

    /// Prints every line whose wait for the stage ran out.
    pub(super) fn release_expired(&mut self, now: Instant, tx: &EventSender) {
        self.release(tx, |held| now >= held.deadline);
    }

    fn release(&mut self, tx: &EventSender, due: impl Fn(&HeldLine) -> bool) {
        if self.held.is_empty() {
            return;
        }
        let (ready, waiting): (Vec<_>, Vec<_>) =
            std::mem::take(&mut self.held).into_iter().partition(due);
        self.held = waiting;
        for held in ready {
            let _ = tx.send(AgentEvent::ChatLine { line: held.line });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{BattleResultMeta, ChatChannel};
    use kuluu_snapshot::{BattlePacketKind, BattleResultSlot};

    fn line(actor: u32, message_id: u16, slot: BattleResultSlot) -> ChatLine {
        ChatLine {
            channel: ChatChannel::System,
            sender: String::new(),
            text: format!("{actor}:{message_id}"),
            server_ts: 0,
            spans: Vec::new(),
            relation: None,
            result: None,
            battle: Some(BattleResultMeta {
                packet: BattlePacketKind::Action,
                message_id,
                source_id: actor,
                target_id: 9,
                slot,
            }),
        }
    }

    fn texts(rx: &mut tokio::sync::broadcast::Receiver<AgentEvent>) -> Vec<String> {
        std::iter::from_fn(|| rx.try_recv().ok())
            .filter_map(|event| match event {
                AgentEvent::ChatLine { line } => Some(line.text),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn only_a_chain_line_waits_for_its_actor_s_stage() {
        let (tx, mut rx) = EventSender::channel(8);
        let mut lines = ChainLines::default();
        let now = Instant::now();
        assert!(lines
            .hold(line(1, 185, BattleResultSlot::Main), now)
            .is_some());
        assert!(lines
            .hold(line(1, 163, BattleResultSlot::AdditionalEffect), now)
            .is_some());
        assert!(lines
            .hold(line(1, 295, BattleResultSlot::AdditionalEffect), now)
            .is_none());
        lines.stage_reached(2, &tx);
        assert!(texts(&mut rx).is_empty());
        lines.stage_reached(1, &tx);
        assert_eq!(texts(&mut rx), ["1:295"]);
    }

    #[test]
    fn a_line_with_no_report_prints_after_the_fallback() {
        let (tx, mut rx) = EventSender::channel(8);
        let mut lines = ChainLines::default();
        let now = Instant::now();
        lines.hold(line(1, 295, BattleResultSlot::AdditionalEffect), now);
        lines.release_expired(now + STAGE_FALLBACK - Duration::from_millis(1), &tx);
        assert!(texts(&mut rx).is_empty());
        lines.release_expired(now + STAGE_FALLBACK, &tx);
        assert_eq!(texts(&mut rx), ["1:295"]);
    }
}
