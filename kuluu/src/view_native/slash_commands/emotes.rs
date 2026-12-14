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
        usage: "<c4..c6|6..30> [motion|text]",
        summary: "ring an equipped bell at a note (two octaves from c4)",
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
    (1..=u8::MAX as u16).find(|&id| {
        ffxi_vocab::job_names::abbrev(id).is_some_and(|a| a.eq_ignore_ascii_case(arg))
            || ffxi_vocab::job_names::lookup(id).is_some_and(|n| n.eq_ignore_ascii_case(arg))
    })
}

/// The reference prints nothing for `/bell` alone and refuses a word that is
/// not a note.
pub(super) fn parse_bell(ctx: &SlashCtx) -> SlashOutcome {
    use ffxi_proto::map::emote;
    let mut parts = ctx.rest.split_whitespace();
    let Some(note_arg) = parts.next() else {
        return SILENT;
    };
    let mode_arg = parts.next().unwrap_or("");
    let Some(param) = parse_bell_note(note_arg) else {
        return command_error(ctx);
    };
    emote_outcome(ctx, emote::BELL, mode_arg, param)
}

/// A bell note as its wire Param: raw 6..=30, or a note name over the
/// two-octave c4..c6 range (c4 = 6, chromatic; the retail parser's exact
/// syntax is a retail unknown, bead kuluu-d4u).
pub(super) fn parse_bell_note(arg: &str) -> Option<u16> {
    use ffxi_proto::map::emote::{BELL_NOTE_MAX, BELL_NOTE_MIN};
    let in_range = |p: u16| (BELL_NOTE_MIN..=BELL_NOTE_MAX).contains(&p).then_some(p);
    if let Ok(raw) = arg.parse::<u16>() {
        return in_range(raw);
    }
    let lower = arg.to_ascii_lowercase();
    let mut chars = lower.chars();
    let letter = chars.next()?;
    let semitone: i16 = match letter {
        'c' => 0,
        'd' => 2,
        'e' => 4,
        'f' => 5,
        'g' => 7,
        'a' => 9,
        'b' => 11,
        _ => return None,
    };
    let mut next = chars.next()?;
    let accidental = match next {
        '#' => {
            next = chars.next()?;
            1
        }
        'b' => {
            next = chars.next()?;
            -1
        }
        _ => 0,
    };
    if chars.next().is_some() {
        return None;
    }
    let octave = next.to_digit(10)? as i16;
    const BASE_OCTAVE: i16 = 4;
    const SEMITONES_PER_OCTAVE: i16 = 12;
    let param = BELL_NOTE_MIN as i16
        + (octave - BASE_OCTAVE) * SEMITONES_PER_OCTAVE
        + semitone
        + accidental;
    u16::try_from(param).ok().and_then(in_range)
}
