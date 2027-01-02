//! The `Chat` slash commands, registered by [`ChatCommandsPlugin`].

use bevy::prelude::{App, Plugin};

use super::*;

pub(crate) const CHAT_COMMANDS: &[Command] = &[
    Command {
        names: &["echo"],
        set: CommandSet::Retail,
        usage: "<text>",
        summary: "print text to your own chat log (nothing is sent)",
        handler: |c| SlashOutcome::Echo(c.rest.trim().to_string()),
    },
    Command {
        names: &["say"],
        set: CommandSet::Retail,
        usage: "<text>",
        summary: "say (local chat)",
        handler: |c| chat_or_error(c, 0),
    },
    Command {
        names: &["yell", "y"],
        set: CommandSet::Retail,
        usage: "<text>",
        summary: "yell chat (city areas)",
        handler: |c| chat_or_error(c, ffxi_proto::map::chat_kind::YELL),
    },
    Command {
        names: &["party"],
        set: CommandSet::Retail,
        usage: "<text>",
        summary: "party chat",
        handler: |c| chat_or_error(c, 4),
    },
    Command {
        names: &["shout"],
        set: CommandSet::Retail,
        usage: "<text>",
        summary: "shout chat",
        handler: |c| chat_or_error(c, 1),
    },
    Command {
        names: &["linkshell"],
        set: CommandSet::Retail,
        usage: "<text>",
        summary: "linkshell chat",
        handler: |c| {
            chat_channel_or_error(c, kuluu_render::input_mode::ChatComposeChannel::Linkshell1)
        },
    },
    Command {
        names: &["linkshell2"],
        set: CommandSet::Retail,
        usage: "<text>",
        summary: "second linkshell chat",
        handler: |c| {
            chat_channel_or_error(c, kuluu_render::input_mode::ChatComposeChannel::Linkshell2)
        },
    },
    Command {
        names: &["linkshellmes"],
        set: CommandSet::Retail,
        usage: "[set <text>]",
        summary: "show the linkshell message",
        handler: |c| SlashOutcome::LinkshellMessage {
            slot: 0,
            line: c.line.to_owned(),
        },
    },
    Command {
        names: &["linkshell2mes"],
        set: CommandSet::Retail,
        usage: "[set <text>]",
        summary: "show the second linkshell message",
        handler: |c| SlashOutcome::LinkshellMessage {
            slot: 1,
            line: c.line.to_owned(),
        },
    },
    Command {
        names: &["makelinkshell"],
        set: CommandSet::Retail,
        usage: "[number]",
        summary: "make a linkshell pearl from the equipped shell",
        handler: |c| parse_make_link(c, 0),
    },
    Command {
        names: &["makelinkshell2"],
        set: CommandSet::Retail,
        usage: "[number]",
        summary: "make a linkshell pearl from the second equipped shell",
        handler: |c| parse_make_link(c, 1),
    },
    Command {
        names: &["breaklinkshell", "breaklinkpearl", "breakli"],
        set: CommandSet::Retail,
        usage: "<name>",
        summary: "remove a member from the linkshell group",
        handler: parse_break_link,
    },
    Command {
        names: &["breaklinkshell2"],
        set: CommandSet::Retail,
        usage: "",
        summary: "break the second equipped linkshell",
        handler: |_| SILENT,
    },
    Command {
        names: &["assistj", "aj"],
        set: CommandSet::Retail,
        usage: "<text>",
        summary: "Assist J chat",
        handler: |c| chat_or_error(c, ffxi_proto::map::chat_kind::ASSIST_J),
    },
    Command {
        names: &["assiste", "ae"],
        set: CommandSet::Retail,
        usage: "<text>",
        summary: "Assist E chat",
        handler: |c| chat_or_error(c, ffxi_proto::map::chat_kind::ASSIST_E),
    },
    Command {
        names: &["unity"],
        set: CommandSet::Retail,
        usage: "<text>",
        summary: "unity chat",
        handler: |c| chat_channel_or_error(c, kuluu_render::input_mode::ChatComposeChannel::Unity),
    },
    Command {
        names: &["volunteer"],
        set: CommandSet::Retail,
        usage: "<text>",
        summary: "offer to join a party",
        handler: parse_volunteer,
    },
    Command {
        names: &["translate"],
        set: CommandSet::Retail,
        usage: "<term> [en|ja]",
        summary: "add an Auto-Translate term to your dictionary",
        handler: parse_translate,
    },
    Command {
        names: &["tell"],
        set: CommandSet::Retail,
        usage: "<name> <text>",
        summary: "tell another player",
        handler: parse_tell,
    },
];

/// Registers [`CHAT_COMMANDS`] with the shared dispatcher, once.
pub struct ChatCommandsPlugin;

impl Plugin for ChatCommandsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SlashCommandRegistry>();
        app.world_mut()
            .resource_mut::<SlashCommandRegistry>()
            .register("Chat", CHAT_COMMANDS)
            .unwrap_or_else(|e| panic!("ChatCommandsPlugin: {e}"));
    }
}

/// A chat command with no text is a command error in the reference.
pub(super) fn chat_or_error(c: &SlashCtx, kind: u8) -> SlashOutcome {
    if c.rest.is_empty() {
        command_error(c)
    } else {
        SlashOutcome::Command(AgentCommand::Chat {
            kind,
            text: c.rest.to_string(),
        })
    }
}

pub(super) fn chat_channel_or_error(
    c: &SlashCtx,
    channel: kuluu_render::input_mode::ChatComposeChannel,
) -> SlashOutcome {
    if c.rest.is_empty() {
        command_error(c)
    } else {
        SlashOutcome::SendChatChannel {
            channel,
            text: c.rest.into(),
        }
    }
}

/// `/volunteer <text>`. With a target selected the reference appended
/// ` T1 <name>` to the text and sent no other line
/// (docs/packet-handlers-paired-observations-20261205-survey-131d-w25.json
/// S1_S4_volunteer). Only an NPC target was observed.
fn parse_volunteer(c: &SlashCtx) -> SlashOutcome {
    if c.rest.is_empty() {
        return command_error(c);
    }
    let target = c
        .current_target
        .and_then(|id| c.entities.iter().find(|entity| entity.id == id))
        .and_then(|entity| entity.name.as_deref());
    let text = match target {
        Some(name) => format!("{} T1 {name}", c.rest),
        None => c.rest.to_string(),
    };
    SlashOutcome::Command(AgentCommand::Volunteer { text })
}

/// `/translate <term> [language]`. A quoted term keeps its spaces. A second
/// word names the language of the term: `ja` or `japanese` for Japanese, and
/// English for any other word, so an unquoted two-word name sends its first
/// word. No term and three or more arguments get the command error
/// (docs/packet-handlers-paired-observations-survey-67d9-p25-20261205.json,
/// docs/network-tints-translate-paired-implement-084c-w445-20261225.json).
pub(super) fn parse_translate(c: &SlashCtx) -> SlashOutcome {
    use ffxi_proto::translate::TermLanguage;
    let mut words = split_command_args(c.rest).into_iter();
    let (Some(term), language, None) = (words.next(), words.next(), words.next()) else {
        return command_error(c);
    };
    let from = match language.map(|word| word.to_ascii_lowercase()).as_deref() {
        Some("ja" | "japanese") => TermLanguage::Japanese,
        _ => TermLanguage::English,
    };
    SlashOutcome::Command(AgentCommand::Translate { term, from })
}

/// The request carries the low byte of the number, and 0 for a word that is none.
fn parse_make_link(c: &SlashCtx, slot: usize) -> SlashOutcome {
    let word = c.rest.split_whitespace().next();
    SlashOutcome::LinkshellMake {
        slot,
        number: word.and_then(typed_number).unwrap_or(0) as u8,
    }
}

/// `/breaklinkshell <name>`: the name is checked here and a valid one sends
/// the Link List Kick request. A bare or invalid name is silent, and no line
/// reports the removal to the sender.
pub(super) fn parse_break_link(c: &SlashCtx) -> SlashOutcome {
    match break_link_name(c.rest) {
        Some(name) => SlashOutcome::Command(AgentCommand::LinkshellKick { name }),
        None => SILENT,
    }
}

/// The first word of the arguments when it is 3 to 15 ASCII letters,
/// normalised to an initial capital. Anything else, including non-ASCII
/// text, is rejected.
fn break_link_name(rest: &str) -> Option<String> {
    let word = rest.split_whitespace().next()?;
    let valid = (3..=15).contains(&word.len()) && word.bytes().all(|b| b.is_ascii_alphabetic());
    if !valid {
        return None;
    }
    let mut chars = word.chars();
    let first = chars.next()?.to_ascii_uppercase();
    Some(
        std::iter::once(first)
            .chain(chars.map(|c| c.to_ascii_lowercase()))
            .collect(),
    )
}

/// The reference refuses `/tell` without a name, without text, and with a name
/// of 16 letters or more.
pub(super) fn parse_tell(c: &SlashCtx) -> SlashOutcome {
    let mut parts = c.rest.splitn(2, char::is_whitespace);
    let to = parts.next().unwrap_or("").trim();
    let text = parts.next().unwrap_or("").trim();
    if to.is_empty()
        || text.is_empty()
        || to.chars().count() > crate::recent_tell_store::NAME_MAX_LEN
    {
        command_error(c)
    } else {
        tell_outcome(to, text, c.facts.blacklist)
    }
}

/// A Tell to a well-formed name, or the Blacklist refusal.
pub(crate) fn tell_outcome(
    to: &str,
    text: &str,
    blacklist: &[kuluu_snapshot::BlacklistEntryView],
) -> SlashOutcome {
    if blacklist.iter().any(|e| e.name.eq_ignore_ascii_case(to)) {
        SlashOutcome::Feedback(CommandFeedback::ModeLine {
            log_mode: 123,
            text: "That command cannot be used on players on your blacklist.".into(),
        })
    } else {
        SlashOutcome::Command(AgentCommand::Tell {
            to: to.to_string(),
            text: text.to_string(),
        })
    }
}

#[cfg(test)]
mod break_link_tests {
    use super::break_link_name;

    #[test]
    fn bare_and_out_of_range_names_are_rejected() {
        assert_eq!(break_link_name(""), None);
        assert_eq!(break_link_name("  "), None);
        assert_eq!(break_link_name("ab"), None);
        assert_eq!(break_link_name("abcdefghijklmnop"), None);
    }

    #[test]
    fn non_ascii_and_digits_are_rejected() {
        assert_eq!(break_link_name("Kuluu1"), None);
        assert_eq!(break_link_name("ＫＵＬＵＵ"), None);
        assert_eq!(break_link_name("Kul\u{e9}"), None);
    }

    #[test]
    fn valid_names_take_an_initial_capital() {
        assert_eq!(break_link_name("tRIALek"), Some("Trialek".into()));
        assert_eq!(break_link_name("abc"), Some("Abc".into()));
        assert_eq!(
            break_link_name("abcdefghijklmno"),
            Some("Abcdefghijklmno".into())
        );
    }
}
