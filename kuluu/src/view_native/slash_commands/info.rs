//! Information commands: `/ver`, `/playtime`, `/chatmode`, `/lastsynth`,
//! `/servmes` and `/recast`.
//!
//! Each prints one line the reference printed in a fixed chat mode
//! (docs/slash-command-november-retrial-observations.json). A fact the
//! session has not provided prints the command error, never a line of Kuluu's
//! own.

use super::*;

/// Chat modes the reference printed these answers in.
const VERSION_MODE: u8 = 191;
const PLAY_TIME_MODE: u8 = 139;
const CHAT_MODE_MODE: u8 = 157;
const LAST_SYNTH_MODE: u8 = 123;
const RECAST_MODE: u8 = 121;

pub(super) const INFO_COMMANDS: &[Command] = &[
    Command {
        names: &["?"],
        set: CommandSet::Retail,
        usage: "",
        summary: "list the retail commands this client answers",
        handler: command_list,
    },
    Command {
        names: &["ver"],
        set: CommandSet::Retail,
        usage: "",
        summary: "show the client version",
        handler: version,
    },
    Command {
        names: &["playtime"],
        set: CommandSet::Retail,
        usage: "",
        summary: "show the total time played",
        handler: play_time,
    },
    Command {
        names: &["chatmode"],
        set: CommandSet::Retail,
        usage: "",
        summary: "show the channel plain chat lines go to",
        handler: chat_mode,
    },
    Command {
        names: &["lastsynth"],
        set: CommandSet::Retail,
        usage: "",
        summary: "show the last synthesis",
        handler: last_synthesis,
    },
    Command {
        names: &["servmes"],
        set: CommandSet::Retail,
        usage: "",
        summary: "show the server message again",
        handler: server_message,
    },
    Command {
        names: &["recast"],
        set: CommandSet::Retail,
        usage: "<ability>",
        summary: "show the time left before a job ability is ready",
        handler: recast,
    },
];

/// Chat mode of every `/?` line (docs/slash-question-observation-20261129.json).
const COMMAND_LIST_MODE: u8 = 157;

/// The reference printed the typed `/?`, then each name of the install's
/// command table in row order, one line each, with no category or summary.
/// An install whose table could not be read gets Kuluu's grouped listing.
fn command_list(c: &SlashCtx) -> SlashOutcome {
    if !c.surface.table_loaded() {
        return extension_text(render_help_with(c.surface, c.registry, Surface::Retail));
    }
    let lines = std::iter::once("/?".to_owned())
        .chain(c.surface.command_names().map(|name| format!("/{name}")))
        .collect();
    SlashOutcome::Feedback(CommandFeedback::ModeLines {
        log_mode: COMMAND_LIST_MODE,
        lines,
    })
}

fn mode_line(log_mode: u8, text: String) -> SlashOutcome {
    SlashOutcome::Feedback(CommandFeedback::ModeLine { log_mode, text })
}

/// The reference ignored an argument of `/ver`.
fn version(c: &SlashCtx) -> SlashOutcome {
    match c.surface.client_version() {
        Some(version) => mode_line(VERSION_MODE, format!("version {version}")),
        None => command_error(c),
    }
}

/// The reference ignored an argument of `/playtime`.
fn play_time(c: &SlashCtx) -> SlashOutcome {
    match c.facts.play_time_s {
        Some(total) => mode_line(PLAY_TIME_MODE, play_time_text(total)),
        None => command_error(c),
    }
}

fn play_time_text(total: u64) -> String {
    kuluu_snapshot::play_time_sentence(total)
}

/// The channel a `/chatmode` argument names. Tell, yell and assist modes are
/// unobserved.
fn chat_mode_argument(word: &str) -> Option<kuluu_render::input_mode::ChatComposeChannel> {
    use kuluu_render::input_mode::ChatComposeChannel as Channel;
    let word = word.trim_start_matches('/').to_ascii_lowercase();
    Some(match word.as_str() {
        "say" | "s" => Channel::Say,
        "party" | "p" => Channel::Party,
        "shout" | "sh" => Channel::Shout,
        "linkshell" | "l" => Channel::Linkshell1,
        "linkshell2" | "l2" => Channel::Linkshell2,
        "unity" | "u" => Channel::Unity,
        _ => return None,
    })
}

/// Bare, the command prints the current mode. With a mode word it sets the
/// channel plain lines go to.
fn chat_mode(c: &SlashCtx) -> SlashOutcome {
    let rest = c.rest.trim();
    if !rest.is_empty() {
        return match chat_mode_argument(rest) {
            Some(channel) => SlashOutcome::SetChatMode(channel),
            None => unsupported(c),
        };
    }
    match c.facts.chat_mode_prefix {
        Some(prefix) => mode_line(CHAT_MODE_MODE, format!("(chatmode : {prefix})")),
        None => command_error(c),
    }
}

/// The reference refused with no history. A line for a held recipe is
/// unobserved, so it stays unsupported.
fn last_synthesis(c: &SlashCtx) -> SlashOutcome {
    if !c.rest.trim().is_empty() {
        return unsupported(c);
    }
    match c.facts.synthesis_history_empty {
        Some(true) => mode_line(
            LAST_SYNTH_MODE,
            "You cannot perform this action because no synthesis history exists.".to_owned(),
        ),
        Some(false) => unsupported(c),
        None => command_error(c),
    }
}

/// The reference asked the server for the message again and printed the
/// reply. The session prints it when the reply completes.
fn server_message(c: &SlashCtx) -> SlashOutcome {
    if !c.rest.trim().is_empty() {
        return unsupported(c);
    }
    SlashOutcome::Command(AgentCommand::RequestServerMessage)
}

/// `/recast <ability>` printed `[Name] m:ss` while the ability cooled down. A bare `/recast`, and a
/// word that names no action, printed the command error. A ready ability, an ability the player does
/// not hold and a spell name are unobserved.
fn recast(c: &SlashCtx) -> SlashOutcome {
    let name = c.rest.trim().trim_matches('"').trim();
    if name.is_empty() {
        return command_error(c);
    }
    let (Some(vocabulary), Some(abilities), Some(recasts)) =
        (c.surface.pet_commands(), c.facts.abilities, c.facts.recasts)
    else {
        return command_error(c);
    };
    let held = vocabulary.job_ability(name, abilities.job);
    if held.is_none()
        && vocabulary.job_ability_id(name).is_none()
        && c.surface.spells().map_or_else(
            || ffxi_vocab::spell_names::id_for(name).is_none(),
            |spells| spells.by_name(name).is_none(),
        )
    {
        return command_error(c);
    }
    let remaining = held.and_then(|(id, label)| {
        let group = ffxi_vocab::recast::ability_recast_id(id)?;
        let (_, expiry) = recasts.timers.iter().find(|(g, _)| *g == group)?;
        let left = expiry.saturating_sub(recasts.now);
        (left > 0).then_some((label, left))
    });
    match remaining {
        Some((label, left)) => mode_line(
            RECAST_MODE,
            format!("[{label}] {}", kuluu_render::hud::format_timer(left)),
        ),
        None => unsupported(c),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn play_time_matches_the_reference_sentence() {
        assert_eq!(
            play_time_text(2 * 86_400 + 21 * 60 + 13),
            "Total time played is: 2 days, 0 hours, 21 minutes and 13 seconds."
        );
    }
}
