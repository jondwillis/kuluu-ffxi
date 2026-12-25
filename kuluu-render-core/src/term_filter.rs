//! The Config > Misc. 4 Term Filter admission of shout, yell and assist lines.
//!
//! Observed in docs/term-filter-paired-observations-20261203.json and
//! docs/chat-spam-filter-survey-8d0c-w39-20261208.json: with the option On a
//! shout, yell or assist line whose text holds a `prohibited.txt` entry, or
//! whose sender is one, is dropped; with Display Name Only it prints as the
//! sender and `***This message has been deleted.***`. An `allowed.txt` entry
//! inside the line keeps it. Say, tell and every other channel are never
//! filtered.
//!
//! [`TermFilterRules`] is the contract. The host fills it from the two lists
//! and [`SceneState`](crate::snapshot::SceneState) asks it once for each
//! session line as the line arrives. With no resource, or mode Off, every
//! line is admitted.
//!
//! Entry matching against the text is a case-insensitive substring test. The
//! reference showed an `(i)` entry matching both cases and an `(n)` entry
//! matching lower case; both tags are stripped for the text test.
//!
//! A `prohibited.txt` entry without `(n)` also names a sender: the reference
//! filters that character's neutral shout
//! (docs/term-filter-paired-observations-implement-0e8f-w66-20261224.json).
//! The record does not decide the case rule, partial names, `(i)` entries, or
//! `allowed.txt` against a name. The name test is therefore the whole name in
//! the entry's case, and `allowed.txt` still reads only the text.

use bevy::prelude::*;
use ffxi_proto::assist_channel::speaker_name;
use kuluu_snapshot::{ChatChannel, ChatLine};

/// The text the reference prints in place of a filtered line under Display
/// Name Only. The log prints `Name :` before it, so it starts with a space.
pub const DELETED_TEXT: &str = " ***This message has been deleted.***";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum TermFilterMode {
    #[default]
    Off,
    DisplayNameOnly,
    On,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TermVerdict {
    Keep,
    Drop,
    Replace,
}

#[derive(Resource, Debug, Clone, Default)]
pub struct TermFilterRules {
    pub mode: TermFilterMode,
    prohibited: Vec<String>,
    prohibited_senders: Vec<String>,
    allowed: Vec<String>,
}

/// Entries of one list file: one per line, tags stripped, lower-cased.
pub fn parse_term_list(bytes: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(bytes)
        .lines()
        .map(|line| line.trim_end_matches('\r'))
        .map(|line| {
            line.strip_prefix("(i)")
                .or_else(|| line.strip_prefix("(n)"))
                .unwrap_or(line)
        })
        .filter(|entry| !entry.is_empty())
        .map(str::to_lowercase)
        .collect()
}

/// The sender names of one list file: every entry without `(n)`, in its own
/// case.
fn parse_sender_names(bytes: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(bytes)
        .lines()
        .map(|line| line.trim_end_matches('\r'))
        .filter(|line| !line.starts_with("(n)"))
        .map(|line| line.strip_prefix("(i)").unwrap_or(line))
        .filter(|entry| !entry.is_empty())
        .map(str::to_owned)
        .collect()
}

impl TermFilterRules {
    pub fn new(mode: TermFilterMode, prohibited: &[u8], allowed: &[u8]) -> Self {
        Self {
            mode,
            prohibited: parse_term_list(prohibited),
            prohibited_senders: parse_sender_names(prohibited),
            allowed: parse_term_list(allowed),
        }
    }

    pub fn verdict(&self, line: &ChatLine) -> TermVerdict {
        if self.mode == TermFilterMode::Off
            || !matches!(
                line.channel,
                ChatChannel::Shout
                    | ChatChannel::Yell
                    | ChatChannel::AssistJ
                    | ChatChannel::AssistE
            )
        {
            return TermVerdict::Keep;
        }
        let text = line.text.to_lowercase();
        let holds = |list: &[String]| list.iter().any(|entry| text.contains(entry.as_str()));
        let sender = speaker_name(&line.sender);
        let listed =
            holds(&self.prohibited) || self.prohibited_senders.iter().any(|name| name == sender);
        if !listed || holds(&self.allowed) {
            return TermVerdict::Keep;
        }
        match self.mode {
            TermFilterMode::On => TermVerdict::Drop,
            _ => TermVerdict::Replace,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROHIBITED: &[u8] = b"kuluutermx\n(i)kuluufold\r\n(n)kuluutextonly\n\n";
    const ALLOWED: &[u8] = b"kuluutermx ok\n";

    fn say(channel: ChatChannel, text: &str) -> ChatLine {
        ChatLine {
            channel,
            text: text.into(),
            ..Default::default()
        }
    }

    fn rules(mode: TermFilterMode) -> TermFilterRules {
        TermFilterRules::new(mode, PROHIBITED, ALLOWED)
    }

    #[test]
    fn parser_strips_tags_blank_lines_and_carriage_returns() {
        assert_eq!(
            parse_term_list(PROHIBITED),
            ["kuluutermx", "kuluufold", "kuluutextonly"]
        );
    }

    #[test]
    fn on_drops_filtered_shout_yell_and_assist_lines() {
        let on = rules(TermFilterMode::On);
        for channel in [
            ChatChannel::Shout,
            ChatChannel::Yell,
            ChatChannel::AssistJ,
            ChatChannel::AssistE,
        ] {
            assert_eq!(
                on.verdict(&say(channel, "test kuluutermx test")),
                TermVerdict::Drop
            );
            assert_eq!(
                on.verdict(&say(channel, "test KULUUFOLD test")),
                TermVerdict::Drop
            );
            assert_eq!(
                on.verdict(&say(channel, "test kuluutextonly test")),
                TermVerdict::Drop
            );
            assert_eq!(
                on.verdict(&say(channel, "test plainword test")),
                TermVerdict::Keep
            );
        }
    }

    #[test]
    fn display_name_only_replaces_instead_of_dropping() {
        let dno = rules(TermFilterMode::DisplayNameOnly);
        assert_eq!(
            dno.verdict(&say(ChatChannel::Shout, "test kuluutermx test")),
            TermVerdict::Replace
        );
    }

    #[test]
    fn say_tell_and_other_channels_stay_unfiltered() {
        for mode in [TermFilterMode::On, TermFilterMode::DisplayNameOnly] {
            for channel in [ChatChannel::Say, ChatChannel::Tell, ChatChannel::Party] {
                assert_eq!(
                    rules(mode).verdict(&say(channel, "test kuluutermx test")),
                    TermVerdict::Keep
                );
            }
        }
    }

    #[test]
    fn allowed_entry_wins_over_prohibited() {
        assert_eq!(
            rules(TermFilterMode::On).verdict(&say(ChatChannel::Shout, "test kuluutermx ok test")),
            TermVerdict::Keep
        );
    }

    #[test]
    fn off_and_default_keep_everything() {
        let line = say(ChatChannel::Shout, "test kuluutermx test");
        assert_eq!(rules(TermFilterMode::Off).verdict(&line), TermVerdict::Keep);
        assert_eq!(TermFilterRules::default().verdict(&line), TermVerdict::Keep);
    }

    fn from_sender(channel: ChatChannel, sender: &str) -> ChatLine {
        ChatLine {
            sender: sender.into(),
            ..say(channel, "test plainword test")
        }
    }

    fn name_rules(mode: TermFilterMode, prohibited: &[u8]) -> TermFilterRules {
        TermFilterRules::new(mode, prohibited, b"")
    }

    #[test]
    fn a_listed_sender_name_filters_neutral_text() {
        let line = from_sender(ChatChannel::Shout, "Shadenative");
        assert_eq!(
            name_rules(TermFilterMode::On, b"Shadenative\r\n").verdict(&line),
            TermVerdict::Drop
        );
        assert_eq!(
            name_rules(TermFilterMode::DisplayNameOnly, b"Shadenative\n").verdict(&line),
            TermVerdict::Replace
        );
    }

    #[test]
    fn an_n_tagged_entry_does_not_test_the_sender_but_still_tests_the_text() {
        let on = name_rules(TermFilterMode::On, b"(n)Shadenative\n");
        assert_eq!(
            on.verdict(&from_sender(ChatChannel::Shout, "Shadenative")),
            TermVerdict::Keep
        );
        assert_eq!(
            on.verdict(&say(ChatChannel::Shout, "test Shadenative test")),
            TermVerdict::Drop
        );
    }

    #[test]
    fn say_party_and_tell_from_a_listed_sender_are_kept() {
        for mode in [TermFilterMode::On, TermFilterMode::DisplayNameOnly] {
            for channel in [ChatChannel::Say, ChatChannel::Party, ChatChannel::Tell] {
                assert_eq!(
                    name_rules(mode, b"Shadenative\n")
                        .verdict(&from_sender(channel, "Shadenative")),
                    TermVerdict::Keep
                );
            }
        }
    }

    #[test]
    fn yell_and_assist_senders_are_matched_without_their_decorations() {
        let on = name_rules(TermFilterMode::On, b"Shadenative\n");
        let marker = ffxi_proto::assist_channel::RankIcon::new(1, 1).marker();
        for (channel, sender) in [
            (ChatChannel::Yell, "Shadenative[SSandOria]".to_string()),
            (ChatChannel::AssistJ, format!("{marker}Shadenative")),
            (ChatChannel::AssistE, format!("{marker}Shadenative")),
        ] {
            assert_eq!(
                on.verdict(&from_sender(channel, &sender)),
                TermVerdict::Drop
            );
        }
    }

    #[test]
    fn a_sender_matches_only_the_whole_name_in_the_same_case() {
        let on = name_rules(TermFilterMode::On, b"Shadenative\n");
        for sender in ["Shadenativex", "Shade", "shadenative"] {
            assert_eq!(
                on.verdict(&from_sender(ChatChannel::Shout, sender)),
                TermVerdict::Keep
            );
        }
    }
}
