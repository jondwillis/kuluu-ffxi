//! The chat lines of a synthesis result (s2c 0x06F).
//!
//! The server sends a result code, the product and the broken materials; the
//! client composes the text from install tables. The tables, entries and
//! chat modes are in docs/synthesis-observations.md "Server results".

use ffxi_dat::sysmes::SysMesParams;
use ffxi_dat::xistring::{synthesis_result, XiStringTable, SYNTHESIS_RESULT_FILE_ID};
use ffxi_proto::decode::{CombineAnswer, CombineInfo};

use super::treasure::{chat_lines, SysMesResolver};
use crate::event_bus::EventSender;
use crate::state::{AgentEvent, ChatChannel, ChatLine, ChatSpan, ChatSpanKind};

/// Server result codes (docs/synthesis-observations.md).
pub(crate) mod result {
    pub const SUCCESS: u8 = 0x00;
    pub const FAILED: u8 = 0x01;
    pub const INTERRUPTED: u8 = 0x02;
    pub const BAD_RECIPE: u8 = 0x03;
    pub const CANCELED: u8 = 0x04;
    pub const SKILL_TOO_LOW: u8 = 0x06;
    pub const RARE_ITEM: u8 = 0x07;
    pub const SUCCESS_DESYNTHESIS: u8 = 0x0C;
    pub const INTERRUPTED_CRITICAL: u8 = 0x0E;
}

/// System-message entry of an NQ success; an HQ tier adds its grade.
const SYNTHESIZED: usize = 160;
const HIGHEST_GRADE: i8 = 3;
/// System-message entry of a desynthesis success to its crafter.
const OBTAINED: usize = 169;
/// System-message entries of the line a nearby player's success prints: the
/// crafter's name, "synthesized" and the product, 200 plus the HQ grade, and
/// "obtained" and the product for a desynthesis.
const OBSERVER_SYNTHESIZED: usize = 200;
const OBSERVER_OBTAINED: usize = 205;
/// System-message entry of the line a nearby player's lost material prints.
const OBSERVER_LOST: usize = 204;
/// The text parameter that carries the crafter's name in those entries.
const OBSERVER_NAME_SLOT: usize = 2;
/// System-message entry for one lost material.
const MATERIAL_LOST: usize = 164;
/// The reference printed every result-table line in this chat mode.
const RESULT_CHAT_MODE: u8 = 121;

/// The result-table entry that answers `code`, for the codes that have one.
fn result_entry(code: u8) -> Option<usize> {
    Some(match code {
        result::FAILED => synthesis_result::FAILED,
        result::INTERRUPTED | result::INTERRUPTED_CRITICAL => synthesis_result::INTERRUPTED,
        result::BAD_RECIPE => synthesis_result::BAD_RECIPE,
        result::CANCELED => synthesis_result::CANCELED,
        result::SKILL_TOO_LOW => synthesis_result::SKILL_TOO_LOW,
        result::RARE_ITEM => synthesis_result::RARE_ITEM,
        _ => return None,
    })
}

/// Whether `code` reports a made product.
pub(crate) fn is_success(code: u8) -> bool {
    matches!(code, result::SUCCESS | result::SUCCESS_DESYNTHESIS)
}

impl SysMesResolver {
    /// Prints the lines of one result. The reference prints a success after
    /// the skill-up line that follows it in the datagram, so a success waits
    /// for [`Self::release_held`]; a failure keeps its order.
    pub(super) fn route_synthesis_lines(
        &mut self,
        success: bool,
        lines: Vec<ChatLine>,
        event_tx: &EventSender,
    ) {
        if success {
            self.held.extend(lines);
        } else {
            for line in lines {
                let _ = event_tx.send(AgentEvent::ChatLine { line });
            }
        }
    }

    /// Prints the held lines. Call it once at the end of each datagram.
    pub(super) fn release_held(&mut self, event_tx: &EventSender) {
        for line in std::mem::take(&mut self.held) {
            let _ = event_tx.send(AgentEvent::ChatLine { line });
        }
    }

    /// The lines of one result, in log order: the product line of a success,
    /// or the result line followed by one line for each broken material.
    /// A code without an installed line prints nothing.
    pub(super) fn synthesis_lines(&mut self, answer: &CombineAnswer) -> Vec<ChatLine> {
        if is_success(answer.result) {
            let entry = if answer.result == result::SUCCESS_DESYNTHESIS {
                OBTAINED
            } else {
                SYNTHESIZED + usize::try_from(answer.grade.clamp(0, HIGHEST_GRADE)).unwrap_or(0)
            };
            return self.product_line(entry, answer.item_no, answer.count);
        }
        let mut lines = Vec::new();
        if let Some(text) = result_entry(answer.result).and_then(|entry| self.result_text(entry)) {
            lines.push(ChatLine::plain(
                ChatChannel::GameMessage {
                    log_mode: Some(RESULT_CHAT_MODE),
                },
                "",
                text,
            ));
        } else {
            tracing::debug!(
                code = answer.result,
                "synthesis result without an installed line"
            );
        }
        // The reference prints the critical interruption (0x0E) line alone;
        // result 2 was not observed separately and keeps the lost lines.
        if answer.result == result::INTERRUPTED_CRITICAL {
            return lines;
        }
        for &item in answer.broken.iter().filter(|&&item| item != 0) {
            lines.extend(self.product_line(MATERIAL_LOST, item, 1));
        }
        lines
    }

    /// The line another player's result prints: a success or a desynthesis
    /// success. A failure prints nothing, as in the reference.
    pub(super) fn observer_lines(&mut self, info: &CombineInfo) -> Vec<ChatLine> {
        let name = Some(info.crafter_name.as_str());
        if info.result == result::FAILED {
            return info
                .broken
                .iter()
                .filter(|&&item| item != 0)
                .flat_map(|&item| self.named_product_line(OBSERVER_LOST, item, 1, name))
                .collect();
        }
        let entry = match info.result {
            result::SUCCESS => {
                OBSERVER_SYNTHESIZED
                    + usize::try_from(info.grade.clamp(0, HIGHEST_GRADE)).unwrap_or(0)
            }
            result::SUCCESS_DESYNTHESIS => OBSERVER_OBTAINED,
            _ => return Vec::new(),
        };
        self.named_product_line(entry, info.item_no, info.count, name)
    }

    fn product_line(&mut self, entry: usize, item_no: u16, count: u8) -> Vec<ChatLine> {
        self.named_product_line(entry, item_no, count, None)
    }

    fn named_product_line(
        &mut self,
        entry: usize,
        item_no: u16,
        count: u8,
        crafter: Option<&str>,
    ) -> Vec<ChatLine> {
        let Some(forms) = self.item_forms(item_no) else {
            return Vec::new();
        };
        let mut params = SysMesParams::default();
        params.strings[OBSERVER_NAME_SLOT] = crafter;
        params.b_numbers[0] = i64::from(item_no);
        params.b_numbers[1] = i64::from(count);
        params.e_numbers = params.b_numbers;
        forms.fill(&mut params, 0);
        let lines = self
            .table()
            .and_then(|table| table.message(entry, &params))
            .map(|line| chat_lines(&line))
            .unwrap_or_default();
        self.note_item_macro(item_no, &lines);
        lines
            .into_iter()
            .map(|line| crafter.map_or(line.clone(), |name| colour_name(line, name)))
            .collect()
    }

    fn result_text(&mut self, entry: usize) -> Option<String> {
        XiStringTable::open(self.dat_root()?, SYNTHESIS_RESULT_FILE_ID)?.text(entry)
    }
}

/// Splits the crafter's name off the front of `line` as its own span, so the
/// view draws it in the player-name colour.
fn colour_name(mut line: ChatLine, name: &str) -> ChatLine {
    let Some(first) = line.spans.first() else {
        return line;
    };
    if name.is_empty() || first.kind != ChatSpanKind::Text {
        return line;
    }
    let Some(rest) = first.text.strip_prefix(name) else {
        return line;
    };
    let rest = rest.to_string();
    line.spans[0] = ChatSpan {
        text: name.to_string(),
        kind: ChatSpanKind::PlayerName,
    };
    if !rest.is_empty() {
        line.spans.insert(
            1,
            ChatSpan {
                text: rest,
                kind: ChatSpanKind::Text,
            },
        );
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resolver() -> Option<SysMesResolver> {
        let root = ffxi_dat::archive::open_test_install()?;
        Some(SysMesResolver::new(Some(std::sync::Arc::new(root))))
    }

    fn answer(code: u8, grade: i8, count: u8, item_no: u16) -> CombineAnswer {
        CombineAnswer {
            result: code,
            grade,
            count,
            item_no,
            broken: [0; 8],
            crystal: 4098,
            materials: [688, 0, 0, 0, 0, 0, 0, 0],
        }
    }

    fn drain_texts(rx: &mut tokio::sync::broadcast::Receiver<AgentEvent>) -> Vec<String> {
        let mut out = Vec::new();
        while let Ok(event) = rx.try_recv() {
            if let AgentEvent::ChatLine { line } = event {
                out.push(line.text);
            }
        }
        out
    }

    fn line(text: &str) -> ChatLine {
        ChatLine::plain(ChatChannel::GameMessage { log_mode: None }, "", text)
    }

    #[test]
    fn a_success_prints_after_the_skill_up_of_its_datagram() {
        let (tx, mut rx) = EventSender::channel(16);
        let mut resolver = SysMesResolver::new(None);
        resolver.route_synthesis_lines(true, vec![line("product")], &tx);
        let _ = tx.send(AgentEvent::ChatLine {
            line: line("skill up"),
        });
        resolver.release_held(&tx);
        assert_eq!(drain_texts(&mut rx), ["skill up", "product"]);
        resolver.release_held(&tx);
        assert!(drain_texts(&mut rx).is_empty());
    }

    #[test]
    fn a_failure_prints_before_a_later_line() {
        let (tx, mut rx) = EventSender::channel(16);
        let mut resolver = SysMesResolver::new(None);
        resolver.route_synthesis_lines(false, vec![line("failed"), line("lost")], &tx);
        let _ = tx.send(AgentEvent::ChatLine {
            line: line("skill up"),
        });
        resolver.release_held(&tx);
        assert_eq!(drain_texts(&mut rx), ["failed", "lost", "skill up"]);
    }

    fn texts(lines: &[ChatLine]) -> Vec<String> {
        lines.iter().map(|line| line.text.clone()).collect()
    }

    #[test]
    fn the_observed_result_lines_compose_from_the_install() {
        let Some(mut sysmes) = resolver() else {
            return;
        };
        const LUMBER: u16 = 705;
        const LOG: u16 = 688;
        assert_eq!(
            texts(&sysmes.synthesis_lines(&answer(result::SUCCESS, 0, 1, LUMBER))),
            ["You synthesized a piece of arrowwood lumber."]
        );
        assert_eq!(
            texts(&sysmes.synthesis_lines(&answer(result::SUCCESS, 1, 2, LUMBER))),
            ["You synthesized 2 pieces of arrowwood lumber."]
        );
        let mut broke = answer(result::FAILED, 0, 0, 0);
        broke.broken[0] = LOG;
        let lines = sysmes.synthesis_lines(&broke);
        assert_eq!(
            texts(&lines),
            [
                "Synthesis failed. You lost the crystal you were using.",
                "An arrowwood log was lost."
            ]
        );
        assert!(lines.iter().all(|line| line.channel
            == ChatChannel::GameMessage {
                log_mode: Some(RESULT_CHAT_MODE)
            }));
        let mut hit = answer(result::INTERRUPTED_CRITICAL, 0, 0, 0);
        hit.broken[0] = 16448;
        assert_eq!(
            texts(&sysmes.synthesis_lines(&hit)),
            ["Synthesis interrupted. You lost the crystal and materials you were using."]
        );
        assert_eq!(
            texts(&sysmes.synthesis_lines(&answer(result::BAD_RECIPE, 0, 0, 0))),
            ["Synthesis canceled. That combination of materials cannot be synthesized."]
        );
        assert_eq!(
            texts(&sysmes.synthesis_lines(&answer(result::SKILL_TOO_LOW, 0, 0, 0))),
            ["Synthesis canceled. That formula is beyond your current craft skill level."]
        );
    }

    fn info(code: u8, grade: i8, item_no: u16) -> CombineInfo {
        CombineInfo {
            result: code,
            grade,
            count: 1,
            item_no,
            broken: [0; 8],
            crafter_id: 0x401,
            crafter_name: "Shadenative".into(),
        }
    }

    #[test]
    fn a_desynthesis_success_prints_the_obtained_line_to_its_crafter() {
        let Some(mut sysmes) = resolver() else {
            return;
        };
        assert_eq!(
            texts(&sysmes.synthesis_lines(&answer(result::SUCCESS_DESYNTHESIS, 0, 1, 649))),
            ["You obtained a bronze ingot."]
        );
    }

    #[test]
    fn nearby_players_see_a_success_and_a_desynthesis_but_not_a_failure() {
        let Some(mut sysmes) = resolver() else {
            return;
        };
        let lines = sysmes.observer_lines(&info(result::SUCCESS, 0, 705));
        assert_eq!(
            texts(&lines),
            ["Shadenative synthesized a piece of arrowwood lumber."]
        );
        assert!(lines.iter().all(|line| line.channel
            == ChatChannel::GameMessage {
                log_mode: Some(RESULT_CHAT_MODE)
            }));
        assert_eq!(
            texts(&sysmes.observer_lines(&info(result::SUCCESS_DESYNTHESIS, 0, 649))),
            ["Shadenative obtained a bronze ingot."]
        );
        for code in [result::INTERRUPTED, result::BAD_RECIPE] {
            assert!(sysmes.observer_lines(&info(code, 0, 29695)).is_empty());
        }
    }

    #[test]
    fn nearby_players_see_one_lost_line_for_each_broken_material() {
        let Some(mut sysmes) = resolver() else {
            return;
        };
        let mut broke = info(result::FAILED, 0, 0);
        broke.broken[0] = 688;
        broke.broken[3] = 705;
        let lines = sysmes.observer_lines(&broke);
        assert_eq!(
            texts(&lines),
            [
                "Shadenative lost an arrowwood log.",
                "Shadenative lost a piece of arrowwood lumber."
            ]
        );
        assert_eq!(lines[0].spans[0].kind, ChatSpanKind::PlayerName);
        assert_eq!(lines[0].spans[0].text, "Shadenative");
        assert!(sysmes
            .observer_lines(&info(result::FAILED, 0, 0))
            .is_empty());
    }

    #[test]
    fn the_crafter_name_is_its_own_span_in_a_success_line() {
        let Some(mut sysmes) = resolver() else {
            return;
        };
        let lines = sysmes.observer_lines(&info(result::SUCCESS, 0, 705));
        assert_eq!(lines[0].spans[0].kind, ChatSpanKind::PlayerName);
        assert_eq!(lines[0].spans[1].kind, ChatSpanKind::Text);
        assert!(lines[0].spans[1].text.starts_with(" synthesized"));
    }

    #[test]
    fn the_request_carries_the_crystal_and_each_material_slot() {
        let bytes = super::super::codec::build_subpacket_combine_ask(7, 4098, 7, &[(688, 8)]);
        assert_eq!(bytes.len(), 36);
        let header = u16::from_le_bytes([bytes[0], bytes[1]]);
        assert_eq!(header & 0x1FF, 0x096);
        assert_eq!(usize::from(header >> 9) * 4, 36);
        assert_eq!(u16::from_le_bytes([bytes[2], bytes[3]]), 7);
        assert_eq!(u32::from(bytes[4]), (6 * 695 * 4101) % 127);
        assert_eq!(u16::from_le_bytes([bytes[6], bytes[7]]), 4098);
        assert_eq!((bytes[8], bytes[9]), (7, 1));
        assert_eq!(u16::from_le_bytes([bytes[0x0A], bytes[0x0B]]), 688);
        assert_eq!(bytes[0x1A], 8);
        assert!(bytes[0x0C..0x1A].iter().all(|&b| b == 0));
        assert!(bytes[0x1B..].iter().all(|&b| b == 0));
    }

    /// HashNo of the two reference requests in
    /// docs/synthesis-order-impl-syn-w25-20261205.json.
    #[test]
    fn the_request_hash_matches_the_recorded_requests() {
        let hash = |materials: &[(u16, u8)]| {
            super::super::codec::build_subpacket_combine_ask(0, 4103, 31, materials)[4]
        };
        assert_eq!(hash(&[(635, 32), (859, 33), (4509, 34)]), 0x42);
        let tied = [
            (635, 42),
            (635, 43),
            (635, 44),
            (859, 47),
            (859, 46),
            (859, 45),
            (2129, 48),
            (4509, 49),
        ];
        assert_eq!(hash(&tied), 0x0C);
    }

    #[test]
    fn an_unknown_code_prints_nothing() {
        let mut sysmes = SysMesResolver::new(None);
        assert!(sysmes.synthesis_lines(&answer(0x0D, 0, 0, 0)).is_empty());
    }
}
