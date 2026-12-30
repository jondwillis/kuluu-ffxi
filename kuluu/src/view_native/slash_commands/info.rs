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
/// Pet ability bit `n` of the server's list is ability id `n` plus this.
const PET_ABILITY_ID_BASE: u16 = 512;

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

/// `/recast <name>` for a spell, a job ability or a pet ability, by the rule of
/// docs/recast-command-static-read-20261230.json. Every line names the action
/// with the letters typed. A spell the player cannot cast, or an ability not
/// held, shows `--:--`; a word that names none is the command error.
/// A spell or ability list not yet received refuses nothing.
fn recast(c: &SlashCtx) -> SlashOutcome {
    let args = split_command_args(c.rest);
    let Some(name) = args.first() else {
        return command_error(c);
    };
    let timed = |secs: u32| format!("[{name}] {}", kuluu_render::hud::format_timer(secs));
    let spell = match c.surface.spells() {
        Some(spells) => spells.by_name(name).map(|e| e.id),
        None => ffxi_vocab::spell_names::id_for(name),
    };
    let mut unusable = false;
    if let Some(id) = spell {
        let learned = c.facts.spells_known.is_none_or(|known| known.contains(&id));
        if learned && !c.facts.job_refuses_spell.is_some_and(|refuses| refuses(id)) {
            let next = c.facts.spell_recast_next.and_then(|next| next(id));
            return mode_line(RECAST_MODE, timed(u32::from(next.unwrap_or(0))));
        }
        unusable = true;
    }
    if let Some(vocabulary) = c.surface.pet_commands() {
        if let Some(id) = vocabulary.ability_id(name) {
            let held = c.facts.abilities.is_none_or(|abilities| {
                match id.checked_sub(PET_ABILITY_ID_BASE) {
                    Some(bit) => abilities.pet.contains(&bit),
                    None => abilities.job.contains(&id),
                }
            });
            if held {
                return mode_line(RECAST_MODE, ability_recast(c, vocabulary, id, timed));
            }
            unusable = true;
        }
    }
    if unusable {
        mode_line(RECAST_MODE, format!("[{name}] --:--"))
    } else {
        command_error(c)
    }
}

/// The line of a held ability: the wait, and for a charge ability the wait for
/// its next charge and the charges ready.
fn ability_recast(
    c: &SlashCtx,
    vocabulary: &PetCommandVocabulary,
    id: u16,
    timed: impl Fn(u32) -> String,
) -> String {
    let held = c.facts.abilities.into_iter().flat_map(|abilities| {
        let pet = abilities
            .pet
            .iter()
            .filter_map(|bit| bit.checked_add(PET_ABILITY_ID_BASE));
        abilities.job.iter().copied().chain(pet)
    });
    let id = vocabulary.timer_ability(id, held);
    let remaining = c
        .facts
        .recasts
        .and_then(|recasts| {
            let group = ffxi_vocab::recast::ability_recast_id(id)?;
            let (_, expiry) = recasts.timers.iter().find(|(g, _)| *g == group)?;
            Some(expiry.saturating_sub(recasts.now))
        })
        .unwrap_or(0);
    let charges = c
        .facts
        .ability_charges
        .filter(|_| vocabulary.has_charges(id));
    match charges.map(|charges| charges(id)) {
        None => timed(remaining),
        Some(Some(state)) => format!("{} ({})", timed(state.next_secs), state.charges),
        // The reference gives a job without the charges a count of zero.
        Some(None) => format!("{} (0)", timed(remaining)),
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
