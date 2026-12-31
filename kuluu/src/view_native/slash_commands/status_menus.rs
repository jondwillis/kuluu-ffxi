//! The `Status & Menus` slash commands, registered by [`StatusMenuCommandsPlugin`].

use bevy::prelude::{on_message, App, IntoScheduleConfigs, Message, Plugin, Update};

use super::*;

pub(crate) const STATUS_MENU_COMMANDS: &[Command] = &[
    // "kneel" is deliberately NOT an alias here: retail /kneel is the
    // canned emote (id 3), resolved via the emote fallback.
    // The retail `/kneel` behaviour is unverified here.
    Command {
        names: &["random"],
        set: CommandSet::Retail,
        usage: "[number]",
        summary: "roll a die; players in range see the result",
        handler: |c| {
            let number = c.rest.split_whitespace().next();
            SlashOutcome::Command(AgentCommand::RollDice {
                number: number.map_or(0, |word| typed_number(word).unwrap_or(u32::MAX)),
            })
        },
    },
    Command {
        names: &["sit"],
        set: CommandSet::Retail,
        usage: "[on|off]",
        summary: "sit (locks movement; any movement key stands)",

        handler: parse_sit_command,
    },
    Command {
        names: &["jump"],
        set: CommandSet::Retail,
        usage: "",
        summary: "jump once",
        handler: parse_jump,
    },
    Command {
        names: &["sitchair"],
        set: CommandSet::Retail,
        usage: "[chair number]",
        summary: "sit on a chair, or stand up from one",
        handler: parse_sitchair,
    },
    Command {
        names: &["heal"],
        set: CommandSet::Retail,
        usage: "[on|off]",
        summary: "toggle resting (CAMP)",

        handler: |c| parse_heal(c.rest),
    },
    Command {
        names: &["help", "h"],
        set: CommandSet::Retail,
        usage: "",
        summary: "call for help against the mob you have engaged",
        handler: |c| {
            // The reference sends the self-directed Call for Help request;
            // the server answers with the line or the refusal.
            let self_id = c.self_char_id.unwrap_or(0);
            let self_index = c
                .entities
                .iter()
                .find(|e| e.id == self_id)
                .map(|e| e.act_index)
                .unwrap_or(0);
            SlashOutcome::Command(AgentCommand::Action {
                target_id: self_id,
                target_index: self_index,
                kind: ActionKind::Help,
            })
        },
    },
    Command {
        names: &["dismount"],
        set: CommandSet::Retail,
        usage: "",
        summary: "dismount the chocobo (must be mounted)",
        handler: |c| {
            let self_id = c.self_char_id.unwrap_or(0);
            let self_index = c
                .entities
                .iter()
                .find(|e| e.id == self_id)
                .map(|e| e.act_index)
                .unwrap_or(0);
            SlashOutcome::Command(AgentCommand::Action {
                target_id: self_id,
                target_index: self_index,
                kind: ActionKind::Dismount,
            })
        },
    },
    Command {
        names: &["blockaid"],
        set: CommandSet::Retail,
        usage: "[on|off]",
        summary: "block aid from outside the party, or report the block",
        handler: |c| {
            // The reference sent 1 for `on`, 0 for `off` and 2 for
            // every other form; the server answers with the line.
            let status_id = match c.rest.split_whitespace().next() {
                Some("on") => 1,
                Some("off") => 0,
                _ => 2,
            };
            let self_id = c.self_char_id.unwrap_or(0);
            let self_index = c
                .entities
                .iter()
                .find(|e| e.id == self_id)
                .map(|e| e.act_index)
                .unwrap_or(0);
            SlashOutcome::Command(AgentCommand::Action {
                target_id: self_id,
                target_index: self_index,
                kind: ActionKind::Blockaid { status_id },
            })
        },
    },
    Command {
        names: &["endevent", "endevt", "clearevent", "clearevt"],
        set: CommandSet::Dev,
        usage: "",
        summary: "flush pending NPC events (unblock /logout)",

        handler: |_| SlashOutcome::Command(AgentCommand::EndEvent),
    },
    Command {
        names: &["endcutscene", "endcs", "skipcutscene", "skipcs"],
        set: CommandSet::Dev,
        usage: "[csid]",
        summary: "end a forced cutscene (new-char intro, etc.)",

        handler: |c| parse_endcutscene(c.rest),
    },
    Command {
        names: &["bankwhenfull"],
        set: CommandSet::Agent,
        usage: "<threshold> <mog_house_zoneline>",
        summary: "bank at the Mog House when the inventory fills",
        handler: |c| parse_bank(c.rest),
    },
    Command {
        names: &["minimap", "mm"],
        set: CommandSet::Core,
        usage: "[show|hide|toggle|mode <top|retail|auto>|cull <N>|zoom ...]",
        summary: "drive the minimap HUD (visibility, backend, cull, zoom)",
        handler: |c| parse_minimap(c.rest),
    },
    Command {
        names: &["map"],
        set: CommandSet::Retail,
        usage: "",
        summary: "open the full-screen Map + Widescan menu",
        // The reference opens the map whatever follows the word, except in the
        // Mog House
        // (docs/command-sweep-npc-player-moghouse-paired-observations-implement-0e8f-w86-20261225.json).
        handler: |c| {
            if c.facts.in_mog_house {
                refuse_here()
            } else {
                SlashOutcome::OpenMap
            }
        },
    },
    #[cfg(debug_assertions)]
    Command {
        names: &["widescan", "wscan"],
        set: CommandSet::Dev,
        usage: "",
        summary: "(dev) request the server wide-scan tracking list and echo it to chat",
        handler: |_| SlashOutcome::Widescan,
    },
    Command {
        names: &["clock"],
        set: CommandSet::Retail,
        usage: "",
        summary: "print the Vana'diel and Earth date and time",
        // The reference prints the same lines whatever follows the word.
        handler: |_| SlashOutcome::ClockQuery,
    },
    Command {
        names: &["clockwidget"],
        set: CommandSet::Core,
        usage: "[show|hide|toggle]",
        summary: "toggle the Vana'diel clock widget (same state as the Current Time menu entry)",
        handler: |c| parse_clock(c.rest),
    },
];

/// Registers [`STATUS_MENU_COMMANDS`] with the shared dispatcher, once.
/// A status-menu outcome the chat editor parsed, applied in [`SlashSystems::Apply`].
#[derive(Message, Debug)]
pub struct StatusMenuOutcome(pub SlashOutcome);

/// Applies [`StatusMenuOutcome`] messages in [`SlashSystems::Apply`].
pub struct StatusMenuOutcomePlugin;

impl Plugin for StatusMenuOutcomePlugin {
    /// The command plugin and test apps both add it.
    fn is_unique(&self) -> bool {
        false
    }

    fn build(&self, app: &mut App) {
        app.add_message::<StatusMenuOutcome>().add_systems(
            Update,
            crate::view_native::text_input::apply_status_menu_outcomes
                .in_set(SlashSystems::Apply)
                .run_if(on_message::<StatusMenuOutcome>),
        );
    }
}

pub struct StatusMenuCommandsPlugin;

impl Plugin for StatusMenuCommandsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SlashCommandRegistry>();
        app.world_mut()
            .resource_mut::<SlashCommandRegistry>()
            .register("Status & Menus", STATUS_MENU_COMMANDS)
            .unwrap_or_else(|e| panic!("StatusMenuCommandsPlugin: {e}"));
        app.world_mut()
            .resource_mut::<SlashCommandRegistry>()
            .register("Information", INFO_COMMANDS)
            .unwrap_or_else(|e| panic!("StatusMenuCommandsPlugin: {e}"));
        app.add_plugins(StatusMenuOutcomePlugin);
    }
}

/// Engaged, the reference ignores `/sit` and `/sitchair`: no line, no request,
/// and the player stays engaged
/// (docs/command-sweep-targetpc-resting-engaged-paired-observations-implement-0e8f-w80-20261225.json).
fn parse_sit_command(c: &SlashCtx) -> SlashOutcome {
    if c.facts.attack_stance {
        return SILENT;
    }
    parse_sit(c.rest)
}

/// The reference sits for `/sit zzz`: an unrecognized word toggles.
pub(super) fn parse_sit(rest: &str) -> SlashOutcome {
    SlashOutcome::SetSitStance(match rest.trim() {
        "on" => SitToggle::On,
        "off" => SitToggle::Off,
        _ => SitToggle::Toggle,
    })
}

/// The refusal a command prints in an area that does not allow it.
fn refuse_here() -> SlashOutcome {
    SlashOutcome::Feedback(CommandFeedback::game_message(
        MessageResource::Errors,
        error_message::CANNOT_USE_HERE,
    ))
}

/// The refusal a command prints while resting; it sends no request then.
pub(super) fn while_healing() -> SlashOutcome {
    SlashOutcome::Feedback(CommandFeedback::game_message(
        MessageResource::Errors,
        error_message::WHILE_HEALING,
    ))
}

/// Arguments are ignored (docs/action-shorthand-observations.json). A refused
/// state prints one line and sends nothing.
fn parse_jump(c: &SlashCtx) -> SlashOutcome {
    use kuluu_session::jump_ruling::{jump_ruling, JumpRefusal, JumpRuling, JumpState};
    let facts = &c.facts;
    // The healing and chair facts stand for their status bytes, which a caller
    // without the byte still sets.
    let status = if facts.healing {
        ffxi_proto::decode::animation::HEALING
    } else if facts.on_chair {
        ffxi_proto::decode::animation::SITCHAIR_FIRST
    } else {
        facts.own_status
    };
    let ruling = jump_ruling(JumpState {
        status,
        mounted: facts.mounted,
        fishing: facts.fishing,
        in_event: facts.in_event,
        charmed: facts.charmed,
        costume: facts.costume,
    });
    let index = match ruling {
        JumpRuling::Start => return SlashOutcome::Command(AgentCommand::Jump),
        JumpRuling::Ignore => return SILENT,
        JumpRuling::Refuse(refusal) => match refusal {
            JumpRefusal::Unconscious => error_message::WHILE_UNCONSCIOUS,
            JumpRefusal::Mounted => error_message::WHILE_MOUNTED,
            JumpRefusal::Fishing => error_message::WHILE_FISHING,
            JumpRefusal::Event => error_message::NOT_AT_THIS_TIME,
            JumpRefusal::Charmed => error_message::WHILE_CHARMED,
            JumpRefusal::Healing => error_message::WHILE_HEALING,
            JumpRefusal::Sitting => error_message::WHILE_SITTING,
            JumpRefusal::Synthesis => error_message::DURING_SYNTHESIS,
            JumpRefusal::Costume => error_message::WHILE_IN_COSTUME,
        },
    };
    SlashOutcome::Feedback(CommandFeedback::game_message(
        MessageResource::Errors,
        index,
    ))
}

/// The argument is the chair number; bare, a word or an out-of-range number send 0.
/// Seated, the same request goes out again and the session ends the chair later
/// (docs/action-shorthand-observations.json).
fn parse_sitchair(c: &SlashCtx) -> SlashOutcome {
    if c.facts.healing {
        return while_healing();
    }
    if c.facts.attack_stance {
        return SILENT;
    }
    let chair = c
        .rest
        .trim()
        .parse::<u8>()
        .ok()
        .filter(|&n| {
            n <= ffxi_proto::decode::animation::SITCHAIR_LAST
                - ffxi_proto::decode::animation::SITCHAIR_FIRST
        })
        .unwrap_or(0);
    SlashOutcome::Command(AgentCommand::SitChair {
        mode: 0,
        chair: u32::from(chair),
    })
}

/// The reference rests for `/heal zzz`: an unrecognized word toggles.
pub(super) fn parse_heal(rest: &str) -> SlashOutcome {
    SlashOutcome::Command(AgentCommand::Heal {
        mode: match rest.trim() {
            "on" => HealMode::On,
            "off" => HealMode::Off,
            _ => HealMode::Toggle,
        },
    })
}

pub(super) fn parse_bank(rest: &str) -> SlashOutcome {
    let parts: Vec<&str> = rest.split_ascii_whitespace().collect();
    if parts.len() != 2 {
        return extension_text(
            format!("{EXTENSION_PREFIX}bankwhenfull: usage `{EXTENSION_PREFIX}bankwhenfull <threshold> <mog_house_zoneline>`"),
        );
    }
    let threshold: u8 = match parts[0].parse() {
        Ok(n) => n,
        Err(_) => {
            return extension_text(format!(
                "{EXTENSION_PREFIX}bankwhenfull: bad threshold `{}`",
                parts[0]
            ));
        }
    };
    let mog_house_zoneline: u32 = match parts[1].parse() {
        Ok(n) => n,
        Err(_) => {
            return extension_text(format!(
                "{EXTENSION_PREFIX}bankwhenfull: bad mog_house_zoneline `{}`",
                parts[1]
            ));
        }
    };
    SlashOutcome::Command(AgentCommand::BankWhenFull {
        threshold,
        mog_house_zoneline,
    })
}

pub(super) fn parse_endcutscene(rest: &str) -> SlashOutcome {
    let trimmed = rest.trim();
    if trimmed.is_empty() {
        return SlashOutcome::EndCutscene { event_num: None };
    }
    match trimmed.parse::<u16>() {
        Ok(n) => SlashOutcome::EndCutscene { event_num: Some(n) },
        Err(_) => extension_text(format!("/endcutscene: bad CSID `{trimmed}` (expected u16)")),
    }
}

pub(super) fn parse_clock(rest: &str) -> SlashOutcome {
    let arg = rest.trim().to_ascii_lowercase();
    let setting = match arg.as_str() {
        "" | "toggle" => None,
        "on" | "show" => Some(true),
        "off" | "hide" => Some(false),
        other => {
            return extension_text(format!(
                "/clockwidget: bad arg `{other}` (use show|hide|toggle)"
            ));
        }
    };
    SlashOutcome::SetVanaClock(setting)
}

pub(super) fn parse_minimap(rest: &str) -> SlashOutcome {
    let mut parts = rest.trim().splitn(2, char::is_whitespace);
    let verb = parts.next().unwrap_or("").trim().to_ascii_lowercase();
    let arg = parts.next().unwrap_or("").trim();
    let op = match verb.as_str() {
        "" => MinimapOp::Status,
        "show" | "on" => MinimapOp::Show,
        "hide" | "off" => MinimapOp::Hide,
        "toggle" => MinimapOp::Toggle,
        "mode" => match arg.to_ascii_lowercase().as_str() {
            "top" | "topdown" => MinimapOp::ModeTopDown,
            "retail" => MinimapOp::ModeRetail,
            "auto" | "" => MinimapOp::ModeAuto,
            other => {
                return extension_text(format!(
                    "/minimap mode: bad arg `{other}` (use top|retail|auto)"
                ));
            }
        },
        "cull" => match arg.parse::<f32>() {
            Ok(v) if v.is_finite() && v >= 0.0 => MinimapOp::SetCull(v),
            _ => {
                return extension_text(format!(
                    "/minimap cull: bad value `{arg}` (expected non-negative number)"
                ));
            }
        },
        "zoom" => match arg.to_ascii_lowercase().as_str() {
            "in" => MinimapOp::ZoomIn,
            "out" => MinimapOp::ZoomOut,
            "fit" | "max" | "zone" => MinimapOp::ZoomFit,
            "reset" | "default" => MinimapOp::ZoomReset,
            "" => {
                return extension_text(
                    "/minimap zoom: missing arg (in|out|fit|reset|<radius>)".to_string(),
                );
            }
            num => match num.parse::<f32>() {
                Ok(v) if v.is_finite() && v > 0.0 => MinimapOp::ZoomSet(v),
                _ => {
                    return extension_text(format!(
                        "/minimap zoom: bad arg `{num}` (expected in|out|fit|reset|<radius>)"
                    ));
                }
            },
        },
        other => {
            return extension_text(format!(
                "/minimap: unknown sub `{other}` (use show|hide|toggle|mode|cull|zoom)"
            ));
        }
    };
    SlashOutcome::SetMinimap(op)
}
