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
        usage: "",
        summary: "make a linkshell pearl from the equipped shell",
        handler: |_| SlashOutcome::LinkshellMake { slot: 0 },
    },
    Command {
        names: &["makelinkshell2"],
        set: CommandSet::Retail,
        usage: "",
        summary: "make a linkshell pearl from the second equipped shell",
        handler: |_| SlashOutcome::LinkshellMake { slot: 1 },
    },
    Command {
        names: &["breaklinkshell"],
        set: CommandSet::Retail,
        usage: "",
        summary: "break the equipped linkshell",
        handler: |_| SILENT,
    },
    Command {
        names: &["breaklinkshell2"],
        set: CommandSet::Retail,
        usage: "",
        summary: "break the second equipped linkshell",
        handler: |_| SILENT,
    },
    Command {
        names: &["assistj"],
        set: CommandSet::Retail,
        usage: "<text>",
        summary: "Assist J chat",
        handler: |c| chat_or_error(c, ffxi_proto::map::chat_kind::ASSIST_J),
    },
    Command {
        names: &["assiste"],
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

/// The reference refuses `/tell` without a name and without text.
pub(super) fn parse_tell(c: &SlashCtx) -> SlashOutcome {
    let mut parts = c.rest.splitn(2, char::is_whitespace);
    let to = parts.next().unwrap_or("").trim();
    let text = parts.next().unwrap_or("").trim();
    if to.is_empty() || text.is_empty() {
        command_error(c)
    } else {
        SlashOutcome::Command(AgentCommand::Tell {
            to: to.to_string(),
            text: text.to_string(),
        })
    }
}
