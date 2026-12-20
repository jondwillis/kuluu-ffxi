//! The poll a player started with `/nominate` or `/propose`: the proposer the
//! client remembers for `/vote`, and the chat lines of s2c 0x078 and 0x079
//! (docs/party-poll-packets-20261219.json, kuluu-next-1yjl.12).

use super::*;
use ffxi_proto::decode::{PollPhase, PollResults, PollStart};

/// The chat-log mode of every poll line.
const POLL_LOG_MODE: u8 = 9;

/// What the client keeps of a poll. The map context drops it on a zone change
/// or a disconnect, so a voter who changes zone forgets the proposer, as the
/// reference does.
#[derive(Debug, Default)]
pub(super) struct PartyPollState {
    /// The proposer of the last s2c 0x078 received; `/vote` names it.
    proposer: String,
}

impl PartyPollState {
    pub(super) fn proposer(&self) -> &str {
        &self.proposer
    }

    /// Remembers the proposer and returns the start lines.
    pub(super) fn start(&mut self, start: &PollStart) -> Vec<ChatLine> {
        self.proposer.clone_from(&start.proposer);
        let mut lines = text_lines(&start.text);
        lines.push(poll_line(format!(
            "{}'s proposal to all (cast vote with command: \"/vote ?\"): ",
            start.proposer
        )));
        lines
    }
}

fn poll_line(text: String) -> ChatLine {
    ChatLine::plain(
        ChatChannel::GameMessage {
            log_mode: Some(POLL_LOG_MODE),
        },
        "<server>",
        text,
    )
}

/// One line for each `\n`-separated row; an empty text is one empty line, as
/// the reference prints for a bare `/nominate`.
fn text_lines(text: &str) -> Vec<ChatLine> {
    text.split('\n')
        .map(|row| poll_line(row.to_owned()))
        .collect()
}

/// The lines for s2c 0x079. The current phase prints the counts the client
/// builds itself; the final phase prints the server text.
pub(super) fn results_lines(results: &PollResults) -> Vec<ChatLine> {
    let (mut lines, label) = match results.phase {
        PollPhase::Final => (text_lines(&results.text), "Final"),
        PollPhase::Current | PollPhase::Unknown(_) => {
            let tally: String = (1..usize::from(results.choices_plus_one).min(9))
                .map(|n| format!(" {n}[{}]", results.counts[n]))
                .collect();
            (vec![poll_line(tally)], "Current")
        }
    };
    lines.push(poll_line(format!(
        "{}'s proposal - {label} poll results:",
        results.proposer
    )));
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(lines: &[ChatLine]) -> Vec<&str> {
        lines.iter().map(|l| l.text.as_str()).collect()
    }

    #[test]
    fn start_remembers_the_proposer_and_prints_text_then_header() {
        let mut poll = PartyPollState::default();
        let lines = poll.start(&PollStart {
            proposer_id: 13,
            proposer_index: 0x0400,
            proposer: "Surveythrr".into(),
            text: "[Pick one]\n1:Red\n2:Blue".into(),
        });
        assert_eq!(poll.proposer(), "Surveythrr");
        assert_eq!(
            texts(&lines),
            [
                "[Pick one]",
                "1:Red",
                "2:Blue",
                "Surveythrr's proposal to all (cast vote with command: \"/vote ?\"): "
            ]
        );
        assert!(lines.iter().all(|l| l.channel
            == ChatChannel::GameMessage {
                log_mode: Some(POLL_LOG_MODE)
            }));
    }

    #[test]
    fn a_bare_poll_prints_an_empty_line_first() {
        let mut poll = PartyPollState::default();
        let lines = poll.start(&PollStart {
            proposer_id: 13,
            proposer_index: 0x0400,
            proposer: "A".into(),
            text: String::new(),
        });
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].text, "");
    }

    fn results(phase: PollPhase, text: &str) -> PollResults {
        PollResults {
            counts: [0, 1, 1, 0, 0, 0, 0, 0, 0],
            phase,
            choices_plus_one: 4,
            proposer: "Surveythrr".into(),
            text: text.into(),
        }
    }

    #[test]
    fn current_results_build_the_tally_from_the_counts() {
        let lines = results_lines(&results(PollPhase::Current, ""));
        assert_eq!(
            texts(&lines),
            [
                " 1[1] 2[1] 3[0]",
                "Surveythrr's proposal - Current poll results:"
            ]
        );
    }

    #[test]
    fn final_results_print_the_server_text() {
        let lines = results_lines(&results(PollPhase::Final, "[Pick one]\n1[1]:Red"));
        assert_eq!(
            texts(&lines),
            [
                "[Pick one]",
                "1[1]:Red",
                "Surveythrr's proposal - Final poll results:"
            ]
        );
    }
}
