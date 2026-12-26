//! The `Emotes` slash commands, registered by [`EmoteCommandsPlugin`].

use bevy::prelude::{App, Plugin};

use super::*;

pub(crate) const EMOTE_COMMANDS: &[Command] = &[
    Command {
        names: &["emote"],
        set: CommandSet::Retail,
        usage: "<text>",
        summary: "free-form custom emote text (zone chat channel 8)",
        handler: |c| chat_or_error(c, ffxi_proto::map::chat_kind::EMOTION),
    },
    Command {
        names: &["jobemote"],
        set: CommandSet::Retail,
        usage: "<war|mnk|...> [motion|text]",
        summary: "job gesture (needs its JOB_GESTURE key item)",
        handler: parse_jobemote,
    },
    Command {
        names: &["bell"],
        set: CommandSet::Retail,
        usage: "<c3..c5|1..8> [motion|text]",
        summary: "ring an equipped bell at a note (C3..C5, or 1..8)",
        handler: parse_bell,
    },
    Command {
        names: &["emotelist"],
        set: CommandSet::Dev,
        usage: "",
        summary: "request job-emote/chair unlock flags (c2s 0x119)",
        handler: |_| SlashOutcome::Command(AgentCommand::RequestEmoteList),
    },
];

/// Registers [`EMOTE_COMMANDS`] with the shared dispatcher, once.
pub struct EmoteCommandsPlugin;

impl Plugin for EmoteCommandsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SlashCommandRegistry>();
        app.world_mut()
            .resource_mut::<SlashCommandRegistry>()
            .register("Emotes", EMOTE_COMMANDS)
            .unwrap_or_else(|e| panic!("EmoteCommandsPlugin: {e}"));
    }
}

/// The reference refuses `/jobemote` without a job word, and with a word
/// that names no job.
pub(super) fn parse_jobemote(ctx: &SlashCtx) -> SlashOutcome {
    use ffxi_proto::map::emote;
    let mut parts = ctx.rest.split_whitespace();
    let job_arg = parts.next().unwrap_or("");
    let mode_arg = parts.next().unwrap_or("");
    let Some(job_id) = resolve_job_id(job_arg) else {
        return command_error(ctx);
    };
    emote_outcome(
        ctx,
        emote::JOB,
        mode_arg,
        emote::JOB_PARAM_BASE + (job_id - 1),
    )
}

pub(super) fn resolve_job_id(arg: &str) -> Option<u16> {
    if let Ok(id) = arg.parse::<u16>() {
        return ffxi_vocab::job_names::lookup(id).map(|_| id);
    }
    (1..=u8::MAX as u16)
        .find(|&id| {
            ffxi_vocab::job_names::abbrev(id).is_some_and(|a| a.eq_ignore_ascii_case(arg))
                || ffxi_vocab::job_names::lookup(id).is_some_and(|n| n.eq_ignore_ascii_case(arg))
        })
        .or_else(|| {
            arg.eq_ignore_ascii_case(ffxi_vocab::job_names::SCRAPED_PUPPETMASTER)
                .then_some(18)
        })
}

/// `/bell` with no argument rings the default C4 note (Param 6); the
/// reference refuses a word that is not one of its note spellings.
pub(super) fn parse_bell(ctx: &SlashCtx) -> SlashOutcome {
    use ffxi_proto::map::emote;
    let mut parts = ctx.rest.split_whitespace();
    let note_arg = parts.next();
    let mode_arg = parts.next().unwrap_or("");
    let param = match note_arg {
        None => emote::BELL_DEFAULT_NOTE,
        Some(arg) => match parse_bell_note(arg) {
            Some(param) => param,
            None => return command_error(ctx),
        },
    };
    emote_outcome(ctx, emote::BELL, mode_arg, param)
}

/// A bell note spelling as its wire Param (the reference's 51-entry table).
pub(super) fn parse_bell_note(arg: &str) -> Option<u16> {
    ffxi_proto::map::emote::bell_note_param(arg)
}

#[cfg(test)]
mod tests {
    use super::resolve_job_id;

    #[test]
    fn job_18_is_named_by_both_spellings() {
        for arg in ["Puppetmaster", "puppermaster", "PUP", "18"] {
            assert_eq!(resolve_job_id(arg), Some(18), "{arg}");
        }
    }
}
