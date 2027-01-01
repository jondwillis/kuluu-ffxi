use bevy::prelude::{App, Plugin, Resource};
use ffxi_dat::spell_info::MagicType;
use ffxi_vocab::valid_target::TargetFlags;
use kuluu_render::name_claim::{in_team_block, PC_COLOR_SIDES};
use kuluu_render::Preset;
use kuluu_snapshot::ability_charges::ChargeState;
use kuluu_snapshot::{Entity as WireEntity, Vec3 as WireVec3};

use kuluu_session::state::{
    ActionKind, AgentCommand, CheckKind, ConfigFlag, FlagChange, HealMode, MogMenuRow,
    ReqLogoutKind, StyleLockMode,
};

use crate::view_native::client_options::{OptionCommand, OptionRequest, Switch};
use crate::view_native::command_surface::{
    self, error_message, system_message, CommandFeedback, CommandSet, CommandSurface,
    MessageResource, PetCommandVocabulary, Surface, EXTENSION_HELP_NAMES, EXTENSION_PREFIX,
    FIRST_PARTY_OWNER,
};

mod diagnostics;
pub use diagnostics::{DiagnosticsCommandsPlugin, DiagnosticsOutcome, DiagnosticsOutcomePlugin};

/// Orders slash-command handling. The chat editor parses a line and writes
/// feature outcome messages in `Parse`; each feature plugin applies its own
/// messages in `Apply`, later in the same frame.
#[derive(bevy::prelude::SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SlashSystems {
    Parse,
    Apply,
}
#[cfg(test)]
use diagnostics::*;
mod emotes;
pub use emotes::EmoteCommandsPlugin;
#[cfg(test)]
use emotes::*;
mod chat;
use chat::chat_or_error;
pub(crate) use chat::tell_outcome;
pub use chat::ChatCommandsPlugin;
#[cfg(test)]
use chat::*;
mod movement;
#[cfg(test)]
use movement::*;
pub use movement::{MovementCommandsPlugin, MovementOutcome, MovementOutcomePlugin};
mod combat;
pub use combat::CombatCommandsPlugin;
#[cfg(test)]
use combat::*;
pub(crate) use combat::{self_in_battle, sub_weapon_refusal};
mod status_menus;
#[cfg(test)]
use status_menus::*;
pub use status_menus::{StatusMenuCommandsPlugin, StatusMenuOutcome, StatusMenuOutcomePlugin};
mod info;
use info::INFO_COMMANDS;
mod item;
pub use item::ItemActionDispatchPlugin;
pub(crate) use item::{submit_action, ItemSubmissionBoundary, ItemUseRequest};

const MAX_ZONE_ID: u16 = 600;

/// Retail wraps an action name containing spaces in these (`/ma "Cure II"
/// <me>`), so an argument list cannot simply split on whitespace.
/// Unverified: no tracked observation of retail's quoting.
const ARG_QUOTE: char = '"';
const TARGET_TOKEN_OPEN: char = '<';
const TARGET_TOKEN_CLOSE: char = '>';
const SELF_TARGET_TOKEN: &str = "<me>";

/// The status effect id of Costume; its icon id on the wire is the same.
pub(crate) const COSTUME_EFFECT_ID: u16 = 127;

/// The refusal `/equip` and `/item` print under the Costume effect, in chat mode 123
/// (docs/survey-485f-w25-harvest-festival-observations-20261201.json).
fn refuse_under_costume(c: &SlashCtx) -> Option<SlashOutcome> {
    c.facts.costume.then(|| {
        SlashOutcome::Feedback(CommandFeedback::ModeLine {
            log_mode: 123,
            text: "That command cannot be performed while wearing a costume.".into(),
        })
    })
}
const CURRENT_TARGET_TOKEN: &str = "<t>";
pub(crate) const STNPC_FLAGS: TargetFlags = TargetFlags(TargetFlags::NPC | TargetFlags::ENEMY);

/// The `<stpt>` and `<stal>` masks. These two move a cursor on the party rows.
pub(crate) const STPT_FLAGS: TargetFlags =
    TargetFlags(TargetFlags::SELF | TargetFlags::PLAYER_PARTY);
pub(crate) const STAL_FLAGS: TargetFlags =
    TargetFlags(TargetFlags::SELF | TargetFlags::PLAYER_PARTY | TargetFlags::PLAYER_ALLIANCE);

/// The reference's sub-target tokens: the bare form opens the cursor on the action's
/// own TARGETTYPE mask, the suffixed forms narrow the candidate set.
const SUB_TARGET_TOKENS: &[(&str, Option<u16>)] = &[
    ("<st>", None),
    (
        "<stpc>",
        Some(
            ffxi_vocab::valid_target::TargetFlags::SELF
                | ffxi_vocab::valid_target::TargetFlags::PLAYER_PARTY
                | ffxi_vocab::valid_target::TargetFlags::PLAYER_ALLIANCE
                | ffxi_vocab::valid_target::TargetFlags::PLAYER,
        ),
    ),
    ("<stnpc>", Some(STNPC_FLAGS.0)),
    ("<stpt>", Some(STPT_FLAGS.0)),
    ("<stal>", Some(STAL_FLAGS.0)),
];
/// The candidate filter of a sub-target token in any case, such as `<stnpc>`.
/// `None` for any other word.
pub(super) fn sub_target_token(
    word: &str,
) -> Option<Option<ffxi_vocab::valid_target::TargetFlags>> {
    SUB_TARGET_TOKENS
        .iter()
        .find(|(token, _)| word.eq_ignore_ascii_case(token))
        .map(|(_, narrow)| narrow.map(ffxi_vocab::valid_target::TargetFlags))
}
const BATTLE_TARGET_TOKEN: &str = "<bt>";
const PET_TARGET_TOKEN: &str = "<pet>";

/// Retail target tokens Kuluu parses but has no state to answer with yet, kept
/// apart from a typo so the two report differently.
/// Token list: identified binary, docs/feature-census-target-selectors.json.
const UNRESOLVED_TARGET_TOKENS: &[&str] = &["<ht>", "<r>", "<scan>"];

struct SlashCtx<'a> {
    /// The submitted line, which a command error echoes as typed.
    line: &'a str,
    cmd: &'a str,
    surface: &'a CommandSurface,
    registry: &'a SlashCommandRegistry,

    rest: &'a str,
    entities: &'a [WireEntity],
    self_pos: WireVec3,
    current_target: Option<u32>,
    zone_id: Option<u16>,
    self_char_id: Option<u32>,
    party: &'a [kuluu_snapshot::PartyMember],
    /// Native fishing eligibility, evaluated by the renderer against the
    /// loaded zone collision (`kuluu_render::fishing_spot`).
    fishing: kuluu_render::fishing_spot::FishingGate,
    /// The reactor's engaged target, retail's `<bt>` (docs/feature-census-target-selectors.json).
    battle_target: Option<u32>,
    /// Own pet by act_index, retail's `<pet>` (docs/feature-census-target-selectors.json).
    self_pet_targid: Option<u16>,
    facts: SlashFacts<'a>,
}

/// What a handler reads about the player and the install beyond the scene.
/// The default knows nothing, and a handler then refuses nothing on these
/// grounds.
#[derive(Clone, Copy, Default)]
pub struct SlashFacts<'a> {
    /// The order Party > Rearrange gave the own party's list
    /// (`PartyRowOrder`), for the `<pN>` targets. Empty is the server's order.
    pub party_order: &'a [u32],
    /// Spells the player has learned. `None` until the server's list arrives.
    pub spells_known: Option<&'a [u16]>,
    /// Whether the job and level rule refuses the spell. `None`, or an input
    /// the rule lacks, refuses nothing.
    pub job_refuses_spell: Option<&'a dyn Fn(u16) -> bool>,
    /// Seconds until a spell can be cast again. `None`, or no answer, reads as
    /// ready.
    pub spell_recast_next: Option<&'a dyn Fn(u16) -> Option<u16>>,
    /// The charges of a charge ability on the current jobs.
    pub ability_charges: Option<&'a dyn Fn(u16) -> Option<ChargeState>>,
    /// The actors the player's options keep the target cursor from taking,
    /// with the scene that decides them. `None` passes over nothing.
    #[cfg(feature = "enhanced-targetname")]
    pub cursor_ignores: Option<(
        kuluu_render::target_state::CursorIgnores,
        &'a kuluu_snapshot::SceneSnapshot,
    )>,
    /// What `/equip` reads. `None` makes every `/equip` silent.
    pub gear: Option<GearFacts<'a>>,
    /// The entity picked for a held line's `<st>`. The line's sub-target
    /// token resolves to it; without it `/check`, `/target` and the emotes
    /// hold for a pick.
    pub sub_target_pick: Option<u32>,
    /// The last confirmed sub-target pick in this zone (`<lastst>`).
    pub last_sub_target: Option<u32>,
    /// The player's job and pet abilities. `None` until the server's lists
    /// arrive; `/pet` and `/bstpet` then name nothing.
    pub abilities: Option<AbilityFacts<'a>>,
    /// The monipulator's learned skills by id and name. `None` for a player
    /// who is not a monipulator.
    pub monster_skills: Option<&'a [(u16, String)]>,
    /// The server reports the drawn-weapon stance even when the battle target has disappeared.
    pub attack_stance: bool,
    /// A sub-target cursor is up (`SceneState::sub_target_open`).
    pub sub_target_open: bool,
    /// The box that the open Delivery Box window shows.
    pub delivery_box: Option<kuluu_snapshot::DeliveryBoxNo>,
    /// The trade window with another player is open.
    pub trading: bool,
    /// The player rides a mount, as the server's own status reports it.
    pub mounted: bool,
    /// The player is resting with `/heal`.
    pub healing: bool,
    /// The server reports the player seated on a chair.
    pub on_chair: bool,
    /// The server animation byte of the own character.
    pub own_status: u8,
    /// The server has charmed the player.
    pub charmed: bool,
    /// The player is K.O.
    pub unconscious: bool,
    /// The Costume status effect is active. `/equip` and `/item` refuse then.
    pub costume: bool,
    /// What the `/dig` rule reads. `None` sends every `/dig`.
    pub dig: Option<super::dig_gate::DigFacts>,
    /// The player stands in their own Mog House.
    pub own_mog_house: bool,
    /// A starting city's Mog House whose own house record has not arrived.
    pub house_record_pending: bool,
    /// The player chose a job at a Moogle a moment ago.
    pub moogle_menu_held: bool,
    /// The Mog House is in a city outside the player's home nation.
    pub mog_house_away: bool,
    /// The player's own Mog House is open to visitors.
    pub mog_house_open: bool,
    /// The Mog House has its second floor.
    pub second_floor: bool,
    /// The Emote List or the Mount list is on screen under the line.
    pub emote_or_mount_list_open: bool,
    /// No Gardening plugin is composed, so `/garden` does nothing.
    pub gardening_omitted: bool,
    /// The room layout is being changed: a Mog House Layout level is up.
    pub mog_house_layout: bool,
    /// An event frame is up.
    pub in_event: bool,
    /// The player is fishing: any fishing animation byte or an open fishing session.
    pub fishing: bool,
    /// The player is inside a Mog House, their own or another character's.
    pub in_mog_house: bool,
    /// The party member `/focustarget` holds, while focus targeting is on.
    pub focus_target: Option<u32>,
    /// The non-player the F8 rule picks now, which `/targetnpc` selects.
    pub nearest_non_player: Option<u32>,
    /// The other player the same rule picks now, which `/targetpc` selects.
    pub nearest_player: Option<u32>,
    /// The monster the same rule picks now, which `/targetbnpc` selects.
    pub nearest_enemy: Option<u32>,
    /// The session play time in seconds. `None` until the server reports it.
    pub play_time_s: Option<u64>,
    /// The chat editor's default channel as its command prefix, such as
    /// `/say `. `None` without a chat owner.
    pub chat_mode_prefix: Option<&'a str>,
    /// Whether the synthesis History holds no recipe. `None` without a
    /// synthesis owner.
    pub synthesis_history_empty: Option<bool>,
    /// The job ability recast timers. `None` until the server's list arrives.
    pub recasts: Option<RecastFacts<'a>>,
    /// The Blacklist. `/tell` to a listed player is refused, and a delete
    /// request carries the listed id.
    pub blacklist: &'a [kuluu_snapshot::BlacklistEntryView],
}

/// Job ability recast expiries and the clock they are read against.
#[derive(Clone, Copy)]
pub struct RecastFacts<'a> {
    /// (recast group id, absolute expiry) pairs.
    pub timers: &'a [(u16, u32)],
    /// [`kuluu_snapshot::recast_now_unix`] at the time of the command.
    pub now: u32,
}

/// The server's ability lists as `/pet` and `/bstpet` read them.
#[derive(Clone, Copy)]
pub struct AbilityFacts<'a> {
    /// Job ability ids.
    pub job: &'a [u16],
    /// Pet ability bits; ability id 512 + bit.
    pub pet: &'a [u16],
}

/// The player's inventory and job as `/equip` reads them.
#[derive(Clone, Copy)]
pub struct GearFacts<'a> {
    pub inventory: &'a [kuluu_snapshot::InventoryItem],
    pub equipped: &'a [Option<kuluu_snapshot::EquippedRef>],
    /// Zero while the job is not known; then the server judges the item.
    pub main_job: u8,
    pub main_level: u8,
    /// Job trait ids from the abilities packet, or `None` before it arrives.
    /// Without them the server judges a sub-weapon.
    pub traits: Option<&'a [u16]>,
    /// The names a typed item may match: the list name, such as "Willow
    /// Fish. Rod", and the log name, such as "willow fishing rod". The
    /// reference equipped the rod from its log name (survey ref-sh5).
    pub item_names: &'a dyn Fn(u16) -> Vec<String>,
    /// The item record's race mask, one bit per race id, or `None` without the
    /// item record. A zero mask restricts nobody.
    pub item_races: &'a dyn Fn(u16) -> Option<u16>,
}

pub(crate) struct Command {
    /// A [`CommandSet::Retail`] entry names the long form of every retail
    /// command it answers, and the install's table supplies their aliases.
    /// Every other set owns its whole list, because nothing else names them.
    names: &'static [&'static str],
    set: CommandSet,
    usage: &'static str,
    summary: &'static str,
    handler: fn(&SlashCtx) -> SlashOutcome,
}

impl Command {
    fn prefix(&self) -> &'static str {
        if self.set.is_retail() {
            "/"
        } else {
            EXTENSION_PREFIX
        }
    }
}

/// Built-in commands, then the groups selected plugins registered.
fn commands(registry: &SlashCommandRegistry) -> impl Iterator<Item = &Command> {
    COMMANDS
        .iter()
        .chain(registry.groups.iter())
        .flat_map(|(_, cmds)| cmds.iter())
}

/// Command groups added by selectable plugins (kuluu-next-5te.2). Each name
/// has one owner: a group whose name a built-in or earlier group already
/// claims on the same surface (retail `/` or extension `//`) is rejected.
#[derive(Resource, Default)]
pub struct SlashCommandRegistry {
    groups: Vec<(&'static str, &'static [Command])>,
    gates: Vec<CommandGate>,
}

/// A plugin's rule for a retail word, asked before any handler runs. `None`
/// leaves the word to its normal handling.
pub(crate) type CommandGate = fn(&str, &SlashFacts) -> Option<GateRuling>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GateRuling {
    /// Print this error-table entry and do nothing else.
    Refuse(u16),
    /// Do nothing and print nothing.
    Silent,
    /// Print the command error for the typed line.
    CommandError,
    /// Run the command as with no event frame up.
    Run,
}

impl SlashCommandRegistry {
    pub(crate) fn register(
        &mut self,
        title: &'static str,
        group: &'static [Command],
    ) -> Result<(), String> {
        for command in group {
            for name in command.names {
                if commands(self)
                    .any(|c| c.set.is_retail() == command.set.is_retail() && c.names.contains(name))
                {
                    return Err(format!("slash command /{name} already has an owner"));
                }
            }
        }
        self.groups.push((title, group));
        Ok(())
    }

    pub(crate) fn register_gate(&mut self, gate: CommandGate) {
        self.gates.push(gate);
    }

    fn ruling(&self, word: &str, facts: &SlashFacts) -> Option<GateRuling> {
        self.gates.iter().find_map(|gate| gate(word, facts))
    }

    /// Whether this exact group is already registered.
    pub(crate) fn holds(&self, group: &'static [Command]) -> bool {
        self.groups.iter().any(|(_, g)| std::ptr::eq(*g, group))
    }
}

/// Party invite, join, decline, leave, and breakup (kuluu-next-5te). Omitting
/// the plugin leaves these words unclaimed; transport and authoritative party
/// state stay in kuluu-session.
pub(crate) const PARTY_COMMANDS: &[Command] = &[
    Command {
        names: &["partycmd"],
        set: CommandSet::Retail,
        usage: "add|kick|leader|looter <name> | leave | breakup",
        summary: "invite a player, leave, or disband the party",
        handler: parse_party_command,
    },
    Command {
        names: &["join"],
        set: CommandSet::Retail,
        usage: "",
        summary: "accept a party invitation",
        handler: |c| parse_party_response(c.rest, true),
    },
    Command {
        names: &["decline"],
        set: CommandSet::Retail,
        usage: "",
        summary: "decline a party invitation",
        handler: |c| parse_party_response(c.rest, false),
    },
    Command {
        names: &["invite", "inv"],
        set: CommandSet::Retail,
        usage: "[on|off]",
        summary: "raise or lower your seek-party flag",
        handler: parse_invite_command,
    },
    Command {
        names: &["alliancecmd", "acmd"],
        set: CommandSet::Retail,
        usage: "add|kick|leader|looter <name> | leave | breakup",
        summary: "invite a party leader into an alliance, or change the alliance",
        handler: parse_alliance_command,
    },
    Command {
        names: &["autogroup", "ag"],
        set: CommandSet::Retail,
        usage: "[on|off]",
        summary: "accept or refuse automatic party formation",
        handler: parse_autogroup_command,
    },
    Command {
        names: &["recruit", "rec"],
        set: CommandSet::Retail,
        usage: "",
        summary: "recruit command (no-argument form only)",
        handler: bare_party_word,
    },
    Command {
        names: &["nominate", "propose"],
        set: CommandSet::Retail,
        usage: "[channel] [question and choices]",
        summary: "open a poll, or close the active one",
        handler: parse_propose_command,
    },
    Command {
        names: &["vote"],
        set: CommandSet::Retail,
        usage: "[name] [choice]",
        summary: "vote in the active poll",
        handler: parse_vote_command,
    },
    Command {
        names: &["partyrequestcmd", "prcmd"],
        set: CommandSet::Retail,
        usage: "add|remove <name>",
        summary: "ask a party leader to let you join, or withdraw the request",
        handler: parse_party_request_command,
    },
];

/// The reference ran these words silently with no argument and no packet
/// (docs/command-sweep-20261111.json). Forms with an argument are unobserved,
/// so they stay unsupported and send nothing.
fn bare_party_word(c: &SlashCtx) -> SlashOutcome {
    if c.rest.trim().is_empty() {
        SILENT
    } else {
        unsupported(c)
    }
}

/// The reference runs `/invite` and `/autogroup` only for a character in no
/// party. In a party every form prints the command error, and in a party that
/// holds only alter egos it prints the authorization refusal; neither sends
/// anything. The target and engagement change none of this
/// (docs/party-flag-command-gate-observations-implement-084c-w743-20261226.json).
fn party_flag_refusal(c: &SlashCtx) -> Option<SlashOutcome> {
    let own = |m: &kuluu_snapshot::PartyMember| Some(m.id) == c.self_char_id;
    if c.party.iter().any(|m| is_trust_id(m.id))
        && c.party.iter().all(|m| own(m) || is_trust_id(m.id))
    {
        return Some(SlashOutcome::Feedback(CommandFeedback::game_message(
            MessageResource::Errors,
            error_message::NOT_AUTHORIZED,
        )));
    }
    let role = kuluu_render::menu_nav::PartyRole::from_table(c.self_char_id, c.party);
    (role != kuluu_render::menu_nav::PartyRole::Solo).then(|| command_error(c))
}

/// Solo, bare `/autogroup` toggles the automatic party flag, `on` and `off`
/// raise and lower it, and no line prints. Any other argument is unobserved.
fn parse_autogroup_command(c: &SlashCtx) -> SlashOutcome {
    party_flag_refusal(c)
        .or_else(|| party_flag_switch(c, ConfigFlag::AutoParty))
        .unwrap_or_else(|| unsupported(c))
}

/// The bare, `on` and `off` forms that `/invite` and `/autogroup` share. `None` for
/// any other argument.
fn party_flag_switch(c: &SlashCtx, flag: ConfigFlag) -> Option<SlashOutcome> {
    match c.rest.trim() {
        "" | "on" | "off" => Some(config_flag_switch(
            c,
            flag,
            FlagChange::Raise,
            FlagChange::Lower,
        )),
        _ => None,
    }
}

/// Solo, `on` and `off` raise and lower the seek-party flag of the solo Seek
/// Party row, and the bare form toggles it, as the client's help for `/invite`
/// states. A targeted player is not invited. The reference answered
/// `/invite <name>` with the command error and sent nothing
/// (docs/party-commands-and-log-reroute-paired-observations-implement-0e8f-w76-20261224.json).
/// More than one word is unobserved.
fn parse_invite_command(c: &SlashCtx) -> SlashOutcome {
    party_flag_refusal(c)
        .or_else(|| party_flag_switch(c, ConfigFlag::Seek))
        .unwrap_or_else(|| {
            if c.rest.split_whitespace().count() == 1 {
                command_error(c)
            } else {
                unsupported(c)
            }
        })
}

/// A number as the client reads it after a command: decimal, hexadecimal after
/// `0x` or `$`, and binary after `%`. Any other word is no number, and a value
/// past 32 bits keeps its low 32
/// (docs/charts/packet-requests-not-sent.md#typed-numbers).
pub(crate) fn typed_number(word: &str) -> Option<u32> {
    let hexadecimal = word.strip_prefix("0x").or_else(|| word.strip_prefix('$'));
    let (digits, radix) = if let Some(rest) = hexadecimal {
        (rest, 16)
    } else if let Some(rest) = word.strip_prefix('%') {
        (rest, 2)
    } else {
        (word, 10)
    };
    if digits.is_empty() {
        return None;
    }
    digits.chars().try_fold(0u32, |value, digit| {
        Some(
            value
                .wrapping_mul(radix)
                .wrapping_add(digit.to_digit(radix)?),
        )
    })
}

/// `/acmd add <name>` sends the alliance invite (c2s 0x06E, kind 5). The
/// bare form is silent. `/acmd breakup` sends for the alliance leader and is
/// silent for anyone else
/// (docs/charts/packet-requests-not-sent.md#alliance-breakup-command).
fn parse_alliance_command(c: &SlashCtx) -> SlashOutcome {
    let mut args = c.rest.split_whitespace();
    match (args.next(), args.next(), args.next()) {
        (Some(op), Some(name), None) if op.eq_ignore_ascii_case("add") => {
            SlashOutcome::Command(AgentCommand::AllianceInvite { name: name.into() })
        }
        (Some(op), Some(name), None) if op.eq_ignore_ascii_case("leader") => {
            SlashOutcome::Command(AgentCommand::AllianceLeader { name: name.into() })
        }
        (Some(op), Some(name), None) if op.eq_ignore_ascii_case("kick") => {
            SlashOutcome::Command(AgentCommand::AllianceKick { name: name.into() })
        }
        (Some(op), None, _) if op.eq_ignore_ascii_case("leave") => {
            SlashOutcome::Command(AgentCommand::AllianceLeave)
        }
        (Some(op), name, _) if op.eq_ignore_ascii_case("looter") => {
            named_member_command(c, name, |name| AgentCommand::AllianceQuartermaster { name })
        }
        (Some(op), _, _) if op.eq_ignore_ascii_case("breakup") => {
            let leads = c
                .party
                .iter()
                .any(|member| Some(member.id) == c.self_char_id && member.is_alliance_leader);
            if leads {
                SlashOutcome::Command(AgentCommand::AllianceBreakup)
            } else {
                SILENT
            }
        }
        _ => bare_party_word(c),
    }
}

/// Sends for any name. With none it prints the spelling line before the command
/// error.
fn named_member_command(
    c: &SlashCtx,
    name: Option<&str>,
    command: fn(String) -> AgentCommand,
) -> SlashOutcome {
    match name {
        Some(name) => SlashOutcome::Command(command(name.into())),
        None => SlashOutcome::Feedback(CommandFeedback::CommandErrorWithCause {
            cause: crate::view_native::command_surface::notice_message::NAME_SPELLING,
            echo: c.line.to_owned(),
        }),
    }
}

/// `/partyrequestcmd add <name>` asks that leader to let you join, and `remove
/// <name>` withdraws the request (c2s 0x11C). The bare form is silent; other
/// operations stay unsupported and send nothing (kuluu-next-1yjl.12.2).
fn parse_party_request_command(c: &SlashCtx) -> SlashOutcome {
    let mut args = c.rest.split_whitespace();
    match (args.next(), args.next(), args.next()) {
        (Some(op), Some(name), None) if op.eq_ignore_ascii_case("add") => {
            match party_request_refusal(c, name) {
                Some(entry) => SlashOutcome::Feedback(CommandFeedback::game_message(
                    MessageResource::Errors,
                    entry,
                )),
                None => SlashOutcome::Command(AgentCommand::PartyRequest { name: name.into() }),
            }
        }
        (Some(op), Some(name), None) if op.eq_ignore_ascii_case("remove") => {
            SlashOutcome::Command(AgentCommand::PartyRequestRemove { name: name.into() })
        }
        _ => bare_party_word(c),
    }
}

/// The line that refuses a request to join before it is sent: the leader is on
/// the Blacklist, or is the player or an alter ego
/// (docs/charts/chat-client-side-lines.md).
fn party_request_refusal(c: &SlashCtx, name: &str) -> Option<u16> {
    let target = if name.starts_with('<') {
        let (id, _) = resolve_target_token(name, c).ok()?;
        c.entities.iter().find(|e| e.id == id)
    } else {
        c.entities.iter().find(|e| {
            e.name
                .as_deref()
                .is_some_and(|known| known.eq_ignore_ascii_case(name))
        })
    };
    let leader = target.and_then(|e| e.name.as_deref()).unwrap_or(name);
    if c.facts
        .blacklist
        .iter()
        .any(|entry| entry.name.eq_ignore_ascii_case(leader))
    {
        return Some(error_message::CANNOT_REQUEST_FROM_BLACKLISTED);
    }
    target
        .is_some_and(|e| Some(e.id) == c.self_char_id || is_trust_id(e.id))
        .then_some(error_message::CANNOT_REQUEST_THAT_PARTY)
}

/// `/nominate` and `/propose` take a channel word ahead of the question, and
/// without one the default chat mode chooses the audience. A channel that
/// holds no polls is refused (docs/charts/packet-request-bytes.md).
fn parse_propose_command(c: &SlashCtx) -> SlashOutcome {
    use ffxi_proto::map::poll_audience::{LINKSHELL, LINKSHELL2, PARTY, SAY, SHOUT};
    let rest = c.rest.trim();
    let (word, after) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
    let named = match word {
        "say" | "s" => Some(SAY),
        "shout" | "sh" => Some(SHOUT),
        "party" | "p" => Some(PARTY),
        "linkshell" | "l" => Some(LINKSHELL),
        "linkshell2" | "l2" => Some(LINKSHELL2),
        "tell" | "t" | "unity" | "assistj" | "aj" | "assiste" | "ae" | "emote" | "em" => {
            return no_poll_in_this_chat_mode();
        }
        _ => None,
    };
    let (audience, text) = match (named, c.facts.chat_mode_prefix.map(str::trim)) {
        (Some(audience), _) => (audience, after.trim_start()),
        (None, Some("/tell")) => return no_poll_in_this_chat_mode(),
        (None, Some("/shout")) => (SHOUT, rest),
        (None, Some("/party")) => (PARTY, rest),
        (None, Some("/linkshell")) => (LINKSHELL, rest),
        (None, Some("/linkshell2")) => (LINKSHELL2, rest),
        (None, _) => (SAY, rest),
    };
    SlashOutcome::Command(AgentCommand::PartyPollPropose {
        text: text.to_owned(),
        audience,
    })
}

fn no_poll_in_this_chat_mode() -> SlashOutcome {
    SlashOutcome::Feedback(CommandFeedback::game_message(
        MessageResource::System,
        system_message::NOT_IN_CHAT_MODE,
    ))
}

/// `/vote [name] [n]` sends one request with the choice (0 when absent); the
/// server answers. A number outside 1 to 8, or a name that does not start with
/// a letter or is over 15 characters, is the command error and sends nothing.
fn parse_vote_command(c: &SlashCtx) -> SlashOutcome {
    let choice_of = |word: &str| {
        let digits = word.bytes().take_while(u8::is_ascii_digit).count();
        word[..digits]
            .parse::<u8>()
            .ok()
            .filter(|choice| (1..=8).contains(choice))
    };
    let is_name = |word: &str| {
        word.len() <= 15 && word.starts_with(|first: char| first.is_ascii_alphabetic())
    };
    let words: Vec<&str> = c.rest.split_whitespace().collect();
    let (choice, proposer) = match words[..] {
        [] => (0, None),
        [word] => match choice_of(word) {
            Some(choice) => (choice, None),
            None if is_name(word) => (0, Some(word.to_owned())),
            None => return command_error(c),
        },
        [name, word] if is_name(name) => match choice_of(word) {
            Some(choice) => (choice, Some(name.to_owned())),
            None => return command_error(c),
        },
        _ => return command_error(c),
    };
    SlashOutcome::Command(AgentCommand::PartyPollVote { choice, proposer })
}

/// The first word after the command is the whole argument; the reference
/// set ON for `/autotarget on zzz`.
fn option_command(c: &SlashCtx, command: OptionCommand) -> SlashOutcome {
    // The reference refuses the step command over a sub-target cursor and keeps
    // the step (docs/pointer-groundtargetst-paired-observations-20261202.json gts-7).
    if matches!(command, OptionCommand::SubtargetStep) {
        if let Some(refusal) = combat::refuse_with_sub_target(c) {
            return refusal;
        }
    }
    SlashOutcome::ClientOption(OptionRequest {
        command,
        word: c.rest.split_whitespace().next().map(str::to_owned),
        line: c.line.to_owned(),
    })
}

macro_rules! option_commands {
    ($(($names:expr, $command:expr, $usage:literal, $summary:literal)),* $(,)?) => {
        &[$(Command {
            names: &$names,
            set: CommandSet::Retail,
            usage: $usage,
            summary: $summary,
            handler: |c| option_command(c, $command),
        }),*]
    };
}

/// Client option commands (docs/option-command-observations.json). Omitting
/// the option commands plugin leaves these words unclaimed.
pub(crate) const OPTION_COMMANDS: &[Command] = option_commands![
    (
        ["autotarget"],
        OptionCommand::Switch(Switch::AutoTarget),
        "[on|off]",
        "target the next attacker when the target falls"
    ),
    (
        ["areaeffect"],
        OptionCommand::Switch(Switch::AreaEffect),
        "[on|off]",
        "show area-of-effect ranges"
    ),
    (
        ["ignorepet"],
        OptionCommand::Switch(Switch::IgnorePets),
        "[on|off]",
        "skip other players' pets when targeting"
    ),
    (
        ["ignoretrust", "ignorefaith"],
        OptionCommand::Switch(Switch::IgnoreAlterEgos),
        "[on|off]",
        "skip other players' alter egos when targeting"
    ),
    (
        ["hidetrust", "hidefaith"],
        OptionCommand::Switch(Switch::HideAlterEgos),
        "[on|off]",
        "hide other players' alter egos"
    ),
    (
        ["emotetrust", "emotefaith"],
        OptionCommand::Switch(Switch::AlterEgoEmotes),
        "[on|off]",
        "link alter ego emotes to your own"
    ),
    (
        ["statusparty"],
        OptionCommand::Switch(Switch::PartyStatusIcons),
        "[on|off]",
        "show party members' status icons"
    ),
    (
        ["statustimer"],
        OptionCommand::Switch(Switch::StatusTimers),
        "[on|off]",
        "show the countdown on status icons"
    ),
    (
        ["targetcharaeffect"],
        OptionCommand::Switch(Switch::TargetEffects),
        "[on|off]",
        "show the target's visual effects"
    ),
    (
        ["localsettings"],
        OptionCommand::LocalSettings,
        "distance|charanum|shadows|footeffect|hidearmor|blureffect [value]",
        "set a Config graphics option"
    ),
    (
        ["furcc"],
        OptionCommand::Switch(Switch::FurnishingCameraCollision),
        "[on|off]",
        "let furnishings block the camera"
    ),
    (
        ["yellsw"],
        OptionCommand::Switch(Switch::YellFilter),
        "[on|off]",
        "filter /yell chat"
    ),
    (
        ["assistjsw"],
        OptionCommand::Switch(Switch::AssistJFilter),
        "[on|off]",
        "filter /assistj chat"
    ),
    (
        ["assistesw"],
        OptionCommand::Switch(Switch::AssistEFilter),
        "[on|off]",
        "filter /assiste chat"
    ),
    (
        ["blockhelp"],
        OptionCommand::Switch(Switch::BlockHelp),
        "[on|off]",
        "block the Call for Help command"
    ),
    (
        ["battlebgm"],
        OptionCommand::Switch(Switch::BattleMusicSelfOnly),
        "[on|off]",
        "play battle music only for your own battles"
    ),
    (
        ["bellsw"],
        OptionCommand::Switch(Switch::BellSounds),
        "[on|off]",
        "play bell sounds"
    ),
    (
        ["mutebgm"],
        OptionCommand::Switch(Switch::MuteBgm),
        "[on|off]",
        "mute background music"
    ),
    (
        ["mutese"],
        OptionCommand::Switch(Switch::MuteSfx),
        "[on|off]",
        "mute sound effects"
    ),
    (
        ["names"],
        OptionCommand::Switch(Switch::Names),
        "[on|off]",
        "show or hide overhead names"
    ),
    (
        ["jobmasterdisp"],
        OptionCommand::Switch(Switch::JobMasteryDisplay),
        "[on|off]",
        "show the job mastery stars"
    ),
    (
        ["timestamp"],
        OptionCommand::Timestamp,
        "[off]",
        "step chat timestamps: minutes, seconds, off"
    ),
    (
        ["groundtargetst"],
        OptionCommand::SubtargetStep,
        "[1-100]",
        "set the ground-target cursor step"
    ),
    (
        ["layoutctrl"],
        OptionCommand::LayoutControl,
        "[type1|type2]",
        "set or report how arrows move a furnishing"
    ),
    (
        ["partyinfo"],
        OptionCommand::PartyInfo,
        "showtp [on|off]",
        "show TP on the party list"
    ),
];

/// A command that raises, lowers or toggles one config flag. The reference
/// toggled for the command alone and sent nothing for a word other than `on`
/// or `off` (docs/social-status-observations.json).
fn config_flag_switch(
    c: &SlashCtx,
    flag: ConfigFlag,
    on: FlagChange,
    off: FlagChange,
) -> SlashOutcome {
    let change = match c.rest.split_whitespace().next() {
        None => FlagChange::Toggle,
        Some("on") => on,
        Some("off") => off,
        Some(_) => return SILENT,
    };
    SlashOutcome::Command(AgentCommand::SetConfigFlag { flag, change })
}

/// A Friend List status command. Every form sends the away flag and prints
/// the client's own line, whatever the flag was.
fn friend_list_status(change: FlagChange, line: u16) -> SlashOutcome {
    SlashOutcome::CommandWithFeedback {
        command: AgentCommand::SetConfigFlag {
            flag: ConfigFlag::Away,
            change,
        },
        feedback: CommandFeedback::game_message(MessageResource::System, line),
    }
}

/// `/seacom <1-3> [text]` sets or clears one line of the search comment and
/// prints nothing. The reference answered a missing, zero or non-numeric
/// line with the command error and a 4 with nothing.
fn search_comment_line(c: &SlashCtx) -> SlashOutcome {
    let rest = c.rest.trim_start();
    let (word, text) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
    match word.parse::<u8>() {
        Ok(line @ 1..=3) => SlashOutcome::Command(AgentCommand::SetSearchCommentLine {
            line: line - 1,
            text: text.trim_start().to_owned(),
        }),
        Ok(0) | Err(_) => command_error(c),
        Ok(_) => SILENT,
    }
}

/// Commands that change how other players see the character, and the search
/// comment commands (docs/social-status-observations.json). The server prints
/// the `/anonymous` and `/displayhead` lines when the flag changes.
pub(crate) const SOCIAL_STATUS_COMMANDS: &[Command] = &[
    Command {
        names: &["anonymous"],
        set: CommandSet::Retail,
        usage: "[on|off]",
        summary: "hide your job and level from other players",
        handler: |c| {
            config_flag_switch(
                c,
                ConfigFlag::Anonymous,
                FlagChange::Raise,
                FlagChange::Lower,
            )
        },
    },
    Command {
        names: &["displayhead"],
        set: CommandSet::Retail,
        usage: "[on|off]",
        summary: "show or hide your headgear",
        handler: |c| {
            config_flag_switch(
                c,
                ConfigFlag::HideHeadgear,
                FlagChange::Lower,
                FlagChange::Raise,
            )
        },
    },
    Command {
        names: &["mentor"],
        set: CommandSet::Retail,
        usage: "[on|off]",
        summary: "show or hide your mentor status",
        handler: |c| {
            config_flag_switch(c, ConfigFlag::Mentor, FlagChange::Raise, FlagChange::Lower)
        },
    },
    Command {
        names: &["online"],
        set: CommandSet::Retail,
        usage: "",
        summary: "set your Friend List status to Online",
        handler: |_| friend_list_status(FlagChange::Lower, system_message::FRIEND_LIST_ONLINE),
    },
    Command {
        names: &["away"],
        set: CommandSet::Retail,
        usage: "",
        summary: "set your Friend List status to Away",
        handler: |_| friend_list_status(FlagChange::Raise, system_message::FRIEND_LIST_AWAY),
    },
    Command {
        names: &["hide"],
        set: CommandSet::Retail,
        usage: "",
        summary: "set your Friend List status to Invisible",
        handler: |_| friend_list_status(FlagChange::Lower, system_message::FRIEND_LIST_INVISIBLE),
    },
    Command {
        names: &["seacom"],
        set: CommandSet::Retail,
        usage: "<1-3> [text]",
        summary: "set one line of your search comment",
        handler: search_comment_line,
    },
    Command {
        names: &["seacomup"],
        set: CommandSet::Retail,
        usage: "[genre] [1-3]",
        summary: "register your search comment",
        handler: register_search_comment,
    },
];

/// `/seacomup [genre] [1-3]` registers the comment under a genre. Without a number the subtype is
/// the third; Looking for Friends and Others have one subtype each and take any of the three
/// numbers (docs/charts/packet-requests-not-sent.md#search-comment-types).
fn register_search_comment(c: &SlashCtx) -> SlashOutcome {
    use ffxi_proto::map::search_comment::{Genre, Subtype};
    let mut words = c.rest.split_whitespace();
    let genre = words
        .next()
        .map_or(Some(Genre::Others), Genre::from_command_word);
    let subtype = words.next().map_or(Some(Subtype::Other), |word| {
        // The client reads the digits that start the word.
        let digits = word.split(|c: char| !c.is_ascii_digit()).next()?;
        let row = digits.parse::<usize>().ok()?.checked_sub(1)?;
        Subtype::from_index(row)
    });
    let (Some(genre), Some(subtype)) = (genre, subtype) else {
        return command_error(c);
    };
    SlashOutcome::CommandWithFeedback {
        command: AgentCommand::RegisterSearchComment {
            genre,
            subtype: genre.only_subtype().unwrap_or(subtype),
        },
        feedback: CommandFeedback::game_message(
            MessageResource::Notices,
            SEARCH_COMMENT_REGISTERED,
        ),
    }
}

/// "Registration successful."
const SEARCH_COMMENT_REGISTERED: u16 = 225;

/// Owns the social status and search comment words: registers
/// [`SOCIAL_STATUS_COMMANDS`] with the shared dispatcher. The session holds
/// the flag word and the comment; omitting the plugin leaves the words
/// unclaimed.
pub struct SocialStatusPlugin;

impl Plugin for SocialStatusPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SlashCommandRegistry>();
        app.world_mut()
            .resource_mut::<SlashCommandRegistry>()
            .register("Social status", SOCIAL_STATUS_COMMANDS)
            .unwrap_or_else(|e| panic!("SocialStatusPlugin: {e}"));
    }
}

/// The player search words. A bare `/search` (or `/sea`) asks for the
/// current area and `/search all` for every known area; either takes a job, a
/// level or range and a name. The requests and lines are observed
/// (docs/slash-command-november-followup-observations.json `player_search`,
/// docs/search-filter-region-observations-20261201.json,
/// ffxi-proto/testdata/search/player_search_word_*.hex); other filters are
/// not, so a line with them names the gap.
pub(crate) const SEARCH_COMMANDS: &[Command] = &[
    Command {
        names: &["search"],
        set: CommandSet::Retail,
        usage: "[all] [job] [level[-level]] [name]",
        summary: "search for players by job, level or name, in this area or with all in every area",
        handler: parse_search,
    },
    Command {
        names: &["mutelist"],
        set: CommandSet::Retail,
        usage: "[add | delete name]",
        summary: "open the Mute List",
        handler: mute_list_search,
    },
    Command {
        names: &["recruitlist"],
        set: CommandSet::Retail,
        usage: "",
        summary: "open the Recruit List",
        handler: request_list_search,
    },
];

/// The observed words: `all` first, then a job, a level or range and a name,
/// each optional and in that order. A job is a three-letter code for ids 1 to
/// 22; any other word of letters is a name.
fn search_words(
    rest: &str,
) -> Option<(
    kuluu_snapshot::PlayerSearchScope,
    crate::view_native::text_input::SearchFilter,
)> {
    use crate::view_native::text_input::SearchFilter;
    use kuluu_snapshot::PlayerSearchScope;
    let mut words = rest.split_whitespace().peekable();
    let scope = match words.next_if(|word| word.eq_ignore_ascii_case("all")) {
        Some(_) => PlayerSearchScope::World,
        None => PlayerSearchScope::CurrentArea,
    };
    let mut filter = SearchFilter {
        job: words.peek().and_then(|word| search_job(word)),
        ..SearchFilter::default()
    };
    if filter.job.is_some() {
        words.next();
    }
    filter.levels = words.peek().and_then(|word| search_levels(word));
    if filter.levels.is_some() {
        words.next();
    }
    filter.name = words.next_if(|word| search_name(word)).map(str::to_string);
    words.next().is_none().then_some((scope, filter))
}

/// The most letters a character name holds.
const SEARCH_NAME_LEN: usize = 15;

fn search_name(word: &str) -> bool {
    word.len() <= SEARCH_NAME_LEN
        && word.bytes().all(|byte| byte.is_ascii_alphabetic())
        && !word.eq_ignore_ascii_case("all")
        && search_job(word).is_none()
}

fn search_job(word: &str) -> Option<u8> {
    (1u8..=22).find(|&id| {
        ffxi_vocab::job_names::abbrev(u16::from(id)).is_some_and(|a| a.eq_ignore_ascii_case(word))
    })
}

/// `N` or `N-M` with levels from 1 to 99. The range is sent as typed.
fn search_levels(word: &str) -> Option<(u8, u8)> {
    let level = |text: &str| {
        let value: u8 = text.parse().ok()?;
        (1..=99).contains(&value).then_some(value)
    };
    match word.split_once('-') {
        Some((min, max)) => Some((level(min)?, level(max)?)),
        None => level(word).map(|only| (only, only)),
    }
}

fn parse_search(c: &SlashCtx) -> SlashOutcome {
    use crate::view_native::text_input::{PlayerSearchSubmit, SearchList, SearchOrigin};
    let Some((scope, filter)) = search_words(c.rest) else {
        return unsupported(c);
    };
    SlashOutcome::PlayerSearch(PlayerSearchSubmit {
        scope,
        origin: SearchOrigin::Command,
        filter,
        zone: None,
        name: None,
        list: SearchList::Query,
    })
}

/// `/mutelist` opens the Mute List with or without `add <name>` or
/// `delete <name>`; the reference mutes nobody for either
/// (docs/blacklist-mutelist-reference-observations-implement-ad37-w55-20261216.json).
fn mute_list_search(c: &SlashCtx) -> SlashOutcome {
    let words: Vec<&str> = c.rest.split_whitespace().collect();
    let edit = matches!(
        words.as_slice(),
        [word, _] if word.eq_ignore_ascii_case("add") || word.eq_ignore_ascii_case("delete")
    );
    if words.is_empty() || edit {
        return list_view(crate::view_native::text_input::SearchList::Mute);
    }
    unsupported(c)
}

/// `/recruitlist` opens the list of held party requests, the View Request
/// window, with the World count line.
fn request_list_search(c: &SlashCtx) -> SlashOutcome {
    if !c.rest.trim().is_empty() {
        return unsupported(c);
    }
    list_view(crate::view_native::text_input::SearchList::Requests(
        Default::default(),
    ))
}

fn list_view(list: crate::view_native::text_input::SearchList) -> SlashOutcome {
    use crate::view_native::text_input::{PlayerSearchSubmit, SearchFilter, SearchOrigin};
    SlashOutcome::PlayerSearch(PlayerSearchSubmit {
        scope: kuluu_snapshot::PlayerSearchScope::World,
        origin: SearchOrigin::Command,
        filter: SearchFilter::default(),
        zone: None,
        name: None,
        list,
    })
}

/// `/friendlist`, registered by `FriendListMenuPlugin`. The Blacklist
/// window and every list change are not yet implemented.
pub(crate) const FRIEND_LIST_COMMANDS: &[Command] = &[Command {
    names: &["friendlist"],
    set: CommandSet::Retail,
    usage: "",
    summary: "open the Friend List",
    handler: |c| {
        if c.rest.trim().is_empty() {
            SlashOutcome::OpenFriendList
        } else {
            unsupported(c)
        }
    },
}];

/// `/blacklist` and `/blist`. `add <name>` and `delete <name>` send the
/// edit and open nothing, and words after the name are ignored. With fewer
/// than two words every other form opens the window. With two or more, a
/// first word other than `add` and `delete` does nothing
/// (docs/blacklist-mutelist-reference-observations-implement-ad37-w55-20261216.json;
/// the two-word case is a static read of the pinned client that no observation file records
/// yet).
pub(crate) const BLACKLIST_COMMANDS: &[Command] = &[Command {
    names: &["blacklist", "blist"],
    set: CommandSet::Retail,
    usage: "[add | delete name]",
    summary: "open the Blacklist, or add or delete a player",
    handler: blacklist,
}];

fn blacklist(c: &SlashCtx) -> SlashOutcome {
    use ffxi_proto::blacklist::BlacklistOp;
    let mut words = c.rest.split_whitespace();
    let (Some(verb), Some(name)) = (words.next(), words.next()) else {
        return SlashOutcome::OpenBlacklist;
    };
    let op = if verb.eq_ignore_ascii_case("add") {
        BlacklistOp::Add
    } else if verb.eq_ignore_ascii_case("delete") {
        BlacklistOp::Delete
    } else {
        return SILENT;
    };
    let name: String = name.chars().take(ffxi_proto::blacklist::NAME_LEN).collect();
    let account_id = match op {
        BlacklistOp::Add => 0,
        BlacklistOp::Delete => c
            .facts
            .blacklist
            .iter()
            .find(|e| e.name.eq_ignore_ascii_case(&name))
            .map_or(0, |e| e.id),
    };
    SlashOutcome::Command(AgentCommand::BlacklistEdit {
        op,
        name,
        account_id,
    })
}

/// Owns the player search words: registers [`SEARCH_COMMANDS`] with the
/// shared dispatcher, which writes one `PlayerSearchSubmit` for each. The
/// player search owner sends the query and prints the answer; omitting this
/// plugin leaves the words unclaimed.
pub struct SearchCommandsPlugin;

impl Plugin for SearchCommandsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SlashCommandRegistry>();
        app.world_mut()
            .resource_mut::<SlashCommandRegistry>()
            .register("Search", SEARCH_COMMANDS)
            .unwrap_or_else(|e| panic!("SearchCommandsPlugin: {e}"));
    }
}

/// A typed storage container command. The storage window's owner decides
/// whether the container opens or the command is refused.
#[derive(bevy::prelude::Message, Debug, Clone, PartialEq, Eq)]
pub struct StorageCommandIssued {
    /// The server's number for the container.
    pub container: u8,
    /// The typed line, which a command error repeats.
    pub line: String,
}

/// A typed `/mailbox` or `/deliverybox`. The Delivery Box owner decides
/// whether the box opens or the command is refused.
#[derive(bevy::prelude::Message, Debug, Clone, PartialEq, Eq)]
pub struct DeliveryBoxCommandIssued {
    /// The typed line, which a command error repeats.
    pub line: String,
}

macro_rules! storage_commands {
    ($(($name:literal, $container:ident, $summary:literal)),* $(,)?) => {
        &[$(Command {
            names: &[$name],
            set: CommandSet::Retail,
            usage: "",
            summary: $summary,
            // The reference ignores every argument: `/wardrobe 2` opens the
            // first Mog Wardrobe.
            handler: |c| SlashOutcome::OpenStorage(StorageCommandIssued {
                container: ffxi_proto::map::container::$container,
                line: c.line.to_owned(),
            }),
        }),*]
    };
}

/// One command for each storage container
/// (docs/storage-command-observations.json).
pub(crate) const STORAGE_COMMANDS: &[Command] = storage_commands![
    ("bank", LOC_MOGSAFE, "open your Mog Safe"),
    ("bank2", LOC_MOGSAFE2, "open your Mog Safe 2"),
    ("storage", LOC_STORAGE, "open your Storage"),
    ("locker", LOC_MOGLOCKER, "open your Mog Locker"),
    ("satchel", LOC_MOGSATCHEL, "open your Mog Satchel"),
    ("sack", LOC_MOGSACK, "open your Mog Sack"),
    ("case", LOC_MOGCASE, "open your Mog Case"),
    ("wardrobe", LOC_WARDROBE, "open your Mog Wardrobe"),
    ("wardrobe2", LOC_WARDROBE2, "open your Mog Wardrobe 2"),
    ("wardrobe3", LOC_WARDROBE3, "open your Mog Wardrobe 3"),
    ("wardrobe4", LOC_WARDROBE4, "open your Mog Wardrobe 4"),
    ("wardrobe5", LOC_WARDROBE5, "open your Mog Wardrobe 5"),
    ("wardrobe6", LOC_WARDROBE6, "open your Mog Wardrobe 6"),
    ("wardrobe7", LOC_WARDROBE7, "open your Mog Wardrobe 7"),
    ("wardrobe8", LOC_WARDROBE8, "open your Mog Wardrobe 8"),
    ("recycle", LOC_RECYCLEBIN, "open your Recycling Bin"),
];

/// Owns the storage container words: registers [`STORAGE_COMMANDS`] with the
/// shared dispatcher, which writes one [`StorageCommandIssued`] for each. The
/// storage window's owner reads them; with no owner selected the words do
/// nothing, and with this plugin omitted they are unclaimed.
pub struct StorageCommandsPlugin;

impl Plugin for StorageCommandsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SlashCommandRegistry>();
        app.world_mut()
            .resource_mut::<SlashCommandRegistry>()
            .register("Storage", STORAGE_COMMANDS)
            .unwrap_or_else(|e| panic!("StorageCommandsPlugin: {e}"));
    }
}

/// Whether an allegiance puts the player in a Conflict match, where `<petra>`
/// and `<gatebreach>` expand and the Conflict commands act: the team block
/// without its two sides that play no match.
pub(crate) fn in_conflict(allegiance: u8) -> bool {
    in_team_block(allegiance) && !PC_COLOR_SIDES.contains(&allegiance)
}

fn refuse_outside_conflict() -> SlashOutcome {
    SlashOutcome::Feedback(CommandFeedback::game_message(
        MessageResource::Errors,
        error_message::ONLY_IN_CONFLICT,
    ))
}

/// `/sprint` and `/scout` in a Conflict match ask the server for the action on
/// the player, whatever the Petra count, and print nothing
/// (docs/lock-bundle-ak76-c2s-paired-observations-20261204-w10.json, T3).
/// Unverified lead: the reference was not observed with an argument, and Kuluu
/// ignores one.
fn conflict_self_action(c: &SlashCtx, kind: ActionKind) -> SlashOutcome {
    let me = c
        .self_char_id
        .and_then(|id| c.entities.iter().find(|e| e.id == id));
    match me {
        Some(me) if in_conflict(me.char_flags.allegiance) => {
            SlashOutcome::Command(AgentCommand::Action {
                target_id: me.id,
                target_index: me.act_index,
                kind,
            })
        }
        _ => refuse_outside_conflict(),
    }
}

/// The Ballista commands. Outside Conflict the reference refuses each with
/// one local line and sends nothing
/// (docs/slash-command-november-retrial-observations.json). Unverified lead:
/// `/quarry` was not observed inside a match, so Kuluu refuses it there too.
pub(crate) const CONFLICT_COMMANDS: &[Command] = &[
    Command {
        names: &["quarry"],
        set: CommandSet::Retail,
        usage: "",
        summary: "Conflict: mark a quarry",
        handler: |_| refuse_outside_conflict(),
    },
    Command {
        names: &["scout"],
        set: CommandSet::Retail,
        usage: "",
        summary: "Conflict: scout",
        handler: |c| conflict_self_action(c, ActionKind::Scout),
    },
    Command {
        names: &["sprint"],
        set: CommandSet::Retail,
        usage: "",
        summary: "Conflict: sprint",
        handler: |c| conflict_self_action(c, ActionKind::Sprint),
    },
];

/// Owns the Conflict-only words: registers [`CONFLICT_COMMANDS`] with the
/// shared dispatcher. The plugin holds no state; with it omitted the words
/// are unclaimed.
pub struct ConflictCommandsPlugin;

impl Plugin for ConflictCommandsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SlashCommandRegistry>();
        app.world_mut()
            .resource_mut::<SlashCommandRegistry>()
            .register("Conflict", CONFLICT_COMMANDS)
            .unwrap_or_else(|e| panic!("ConflictCommandsPlugin: {e}"));
    }
}

/// The Mog House words that take a Mog Menu row
/// (docs/command-sweep-npc-player-moghouse-paired-observations-implement-0e8f-w86-20261225.json).
pub(crate) const MOG_HOUSE_COMMANDS: &[Command] = &[
    Command {
        names: &["layout"],
        set: CommandSet::Retail,
        usage: "",
        summary: "rearrange the furniture in your Mog House",
        handler: |c| mog_menu_row_command(c, MogMenuRow::Layout),
    },
    Command {
        names: &["garden"],
        set: CommandSet::Retail,
        usage: "",
        summary: "grow plants in your flowerpots",
        handler: |c| mog_menu_row_command(c, MogMenuRow::Gardening),
    },
    Command {
        names: &["remodel"],
        set: CommandSet::Retail,
        usage: "",
        summary: "change the style of the second floor of your Mog House",
        handler: |c| mog_menu_row_command(c, MogMenuRow::Remodel),
    },
];

/// The answer of a typed house command while the hold after a job choice runs. The reference
/// tests the place and the open windows first
/// (docs/charts/packet-request-bytes.md, Hold after a job choice).
fn refused_after_job_choice(c: &SlashCtx) -> Option<SlashOutcome> {
    c.facts.moogle_menu_held.then(|| command_error(c))
}

/// The refusals come in the reference's order
/// (docs/charts/slash-commands-mog-house-words.md). It ignores an argument.
fn mog_menu_row_command(c: &SlashCtx, row: MogMenuRow) -> SlashOutcome {
    let echo = || Some(c.line.to_owned());
    let errors_line = |index| {
        SlashOutcome::Feedback(CommandFeedback::game_message(
            MessageResource::Errors,
            index,
        ))
    };
    if c.facts.house_record_pending {
        return command_error(c);
    }
    if !c.facts.own_mog_house {
        return if c.facts.in_mog_house {
            SlashOutcome::Feedback(CommandFeedback::ErrorLineAndCommandError {
                index: error_message::ANOTHER_MOG_HOUSE,
                echo: echo(),
            })
        } else {
            command_error(c)
        };
    }
    if c.facts.own_status == ffxi_proto::decode::animation::SYNTH {
        return errors_line(error_message::DURING_SYNTHESIS);
    }
    if c.facts.costume {
        return errors_line(error_message::WHILE_IN_COSTUME);
    }
    if let Some(refusal) = refused_after_job_choice(c) {
        return refusal;
    }
    if row == MogMenuRow::Layout && c.facts.emote_or_mount_list_open {
        return command_error(c);
    }
    if row == MogMenuRow::Gardening {
        if c.facts.gardening_omitted {
            return SILENT;
        }
    } else {
        if c.facts.mog_house_away {
            return errors_line(error_message::MOG_HOUSE_AWAY_FROM_HOME);
        }
        if row == MogMenuRow::Remodel && !c.facts.second_floor {
            return command_error(c);
        }
        if c.facts.mog_house_open {
            return SlashOutcome::Feedback(CommandFeedback::SoundedCommandError { echo: echo() });
        }
    }
    SlashOutcome::Command(AgentCommand::OpenMogMenuRow { row })
}

/// The answer the reference gives a typed word while the room layout is being
/// changed.
#[derive(Debug, Clone, Copy)]
enum LayoutAnswer {
    /// The command runs although the Layout menu is an event frame.
    Runs,
    /// Refused with the changing-the-layout line.
    Changing,
    /// Refused with "You cannot use that command here."
    Here,
    /// The command error, which echoes the line.
    CommandError,
    /// Nothing is printed. Whether the reference sent a request for any of
    /// these words is unobserved; nothing is sent here.
    Silent,
}

/// The observed words in the Layout view, by their answer
/// (docs/ui-open-questions-reference-implement-084c-w443-20261225.json,
/// docs/layout-typed-commands-paired-observations-survey-b64a-w95-20261227.json
/// and a sweep of the view in both clients). A word in no row is left to the
/// event refusal. Some commands are listed under one spelling only. Their other
/// spellings reach this gate as the listed word when the install has a command
/// table.
const LAYOUT_ANSWERS: &[(LayoutAnswer, &[&str])] = &[
    (
        LayoutAnswer::Runs,
        &[
            "sit",
            "wave",
            "say",
            "clock",
            "servmes",
            "ver",
            "chatmode",
            "playtime",
            "random",
            "heal",
            "areaeffect",
            "timestamp",
            "statustimer",
            "lockstyleset",
            "lastsynth",
            "point",
            "bow",
            "salute",
            "cheer",
            "kneel",
            "dance",
            "nominate",
            "propose",
            "vote",
            // `/jump` and `/help` answered with their own handlers' lines.
            "jump",
            "help",
            // Canned emotes. `/aim` with no ranged weapon prints its own line.
            "aim",
            "laugh",
            "cry",
            "no",
            "nod",
            "goodbye",
            "welcome",
            "joy",
            "clap",
            "praise",
            "smile",
            "poke",
            "slap",
            "stagger",
            "sigh",
            "comfort",
            "surprised",
            "amazed",
            "stare",
            "blush",
            "angry",
            "disgusted",
            "muted",
            "doze",
            "panic",
            "grin",
            "dance1",
            "dance2",
            "dance3",
            "dance4",
            "think",
            "fume",
            "doubt",
            "sulk",
            "psych",
            "huh",
            "shocked",
            "hurray",
            "toss",
            // Option and status words, which print their own lines.
            "anonymous",
            "autotarget",
            "online",
            "away",
            "hide",
            "ignorepet",
            "ignorefaith",
            "ignoretrust",
            "layoutctrl",
            "statusparty",
            "groundtargetst",
            "targetcharaeffect",
            "seacomup",
            "yellsw",
            "assistjsw",
            "assistesw",
            "blockaid",
            "blockhelp",
            "battlebgm",
            "bellsw",
            "mutebgm",
            "mutese",
            "lockstyle",
            // Each printed its Conflict line, as outside the view.
            "quarry",
            "scout",
            "sprint",
        ],
    ),
    (
        LayoutAnswer::Changing,
        &[
            "map",
            "bank",
            "layout",
            "garden",
            "equip",
            "check",
            "checkparam",
            "target",
            "equipset",
            "search",
            "checkname",
            "befriend",
            "targetpc",
            "targetnpc",
            "targetbnpc",
            "targetopp",
            "friendlist",
            "blacklist",
            "mutelist",
            "keyitem",
            "quest",
            "mission",
            "regionmap",
            "besiegemap",
            "campaignmap",
            "displayhead",
            "bank2",
            "mailbox",
            "deliverybox",
            "remodel",
            "locker",
            "storage",
            "wardrobe",
            "recycle",
            "furcc",
            "guide",
            "primer",
            "colonizationmap",
            "supportdesk",
            "recruitlist",
            "hidefaith",
            "hidetrust",
            "emotefaith",
            "emotetrust",
            "satchel",
            "sack",
            "case",
            "wardrobe2",
            "wardrobe3",
            "wardrobe4",
            "wardrobe5",
            "wardrobe6",
            "wardrobe7",
            "wardrobe8",
            "mentor",
        ],
    ),
    (
        LayoutAnswer::Here,
        &[
            "ma",
            "magic",
            "ja",
            "jobability",
            "item",
            "weaponskill",
            "ws",
            "monsterskill",
            "ninjutsu",
            "song",
            "pet",
            "bstpet",
        ],
    ),
    (
        LayoutAnswer::CommandError,
        &[
            "itemsearch",
            "mount",
            "recast",
            "returnfaith",
            "returntrust",
            "shoot",
            "follow",
            "jobemote",
            "translate",
            "macro",
            "volunteer",
            "focustarget",
            "seacom",
        ],
    ),
    (
        LayoutAnswer::Silent,
        &[
            "attack",
            "lockon",
            "inventory",
            "jobchange",
            "attackoff",
            "assist",
            "dismount",
            "partycmd",
            "alliancecmd",
            "acmd",
            "join",
            "decline",
            "invite",
            "inv",
            "autogroup",
            "ag",
            "recruit",
            "rec",
            "names",
            "partyinfo",
            "bell",
            "dig",
            "fish",
            "sitchair",
            "automove",
            "partyrequestcmd",
            "jobmasterdisp",
        ],
    ),
];

fn layout_gate(word: &str, facts: &SlashFacts) -> Option<GateRuling> {
    if !facts.mog_house_layout {
        return None;
    }
    let (answer, _) = LAYOUT_ANSWERS
        .iter()
        .find(|(_, words)| words.contains(&word))?;
    Some(match answer {
        LayoutAnswer::Runs => GateRuling::Run,
        LayoutAnswer::Changing => GateRuling::Refuse(error_message::WHILE_CHANGING_LAYOUT),
        LayoutAnswer::Here => GateRuling::Refuse(error_message::CANNOT_USE_HERE),
        LayoutAnswer::CommandError => GateRuling::CommandError,
        LayoutAnswer::Silent => GateRuling::Silent,
    })
}

/// Owns the Mog House words: registers [`MOG_HOUSE_COMMANDS`] with the shared
/// dispatcher, and the gate that refuses commands while the room layout is
/// being changed. With this plugin omitted the words are unclaimed and nothing
/// is refused for the layout.
pub struct MogHouseCommandsPlugin;

impl Plugin for MogHouseCommandsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SlashCommandRegistry>();
        let mut registry = app.world_mut().resource_mut::<SlashCommandRegistry>();
        registry
            .register("Mog House", MOG_HOUSE_COMMANDS)
            .unwrap_or_else(|e| panic!("MogHouseCommandsPlugin: {e}"));
        registry.register_gate(layout_gate);
    }
}

/// The words that open the Delivery Box. The reference gave both the same
/// command id and ignored any argument (docs/storage-command-observations.json).
pub(crate) const DELIVERY_BOX_COMMANDS: &[Command] = &[Command {
    names: &["mailbox", "deliverybox"],
    set: CommandSet::Retail,
    usage: "",
    summary: "open your Delivery Box",
    handler: |c| {
        SlashOutcome::OpenDeliveryBox(DeliveryBoxCommandIssued {
            line: c.line.to_owned(),
        })
    },
}];

/// Owns the Delivery Box words: registers [`DELIVERY_BOX_COMMANDS`] with the
/// shared dispatcher, which writes one [`DeliveryBoxCommandIssued`] for each.
/// Omitting the plugin leaves only these words unclaimed.
pub struct DeliveryBoxCommandsPlugin;

impl Plugin for DeliveryBoxCommandsPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<DeliveryBoxCommandIssued>();
        app.init_resource::<SlashCommandRegistry>();
        app.world_mut()
            .resource_mut::<SlashCommandRegistry>()
            .register("Delivery Box", DELIVERY_BOX_COMMANDS)
            .unwrap_or_else(|e| panic!("DeliveryBoxCommandsPlugin: {e}"));
    }
}

/// Short forms of actions and of the player's saved sets
/// (docs/action-shorthand-observations.json).
pub(crate) const ACTION_SHORTHAND_COMMANDS: &[Command] = &[
    Command {
        names: &["ninjutsu"],
        set: CommandSet::Retail,
        usage: "<spell> [target]",
        summary: "cast a Ninjutsu spell",
        handler: |c| parse_cast_of_kind(c, MagicType::Ninjutsu),
    },
    Command {
        names: &["song"],
        set: CommandSet::Retail,
        usage: "<spell> [target]",
        summary: "sing a song",
        handler: |c| parse_cast_of_kind(c, MagicType::Songs),
    },
    Command {
        names: &["pet"],
        set: CommandSet::Retail,
        usage: "<command> [target]",
        summary: "pet command",
        handler: pet_command,
    },
    Command {
        names: &["bstpet"],
        set: CommandSet::Retail,
        usage: "<number> [target]",
        summary: "pet ability by number",
        handler: bst_pet_command,
    },
    Command {
        names: &["monsterskill"],
        set: CommandSet::Retail,
        usage: "<skill> [target]",
        summary: "monster skill",
        handler: monster_skill_command,
    },
    Command {
        names: &["mount"],
        set: CommandSet::Retail,
        usage: "<name>",
        summary: "call a mount",
        handler: parse_mount,
    },
    Command {
        names: &["trade"],
        set: CommandSet::Retail,
        usage: "",
        summary: "offer to trade with the selected player",
        handler: parse_trade,
    },
    Command {
        names: &["itemsearch"],
        set: CommandSet::Retail,
        usage: "<item>",
        summary: "list where you hold an item",
        // Quotation marks join the words of a name; the reference sent the
        // first argument and ignored the rest.
        handler: |c| match split_command_args(c.rest).into_iter().next() {
            Some(name) => SlashOutcome::Command(AgentCommand::ItemSearch { name }),
            None => command_error(c),
        },
    },
    Command {
        names: &["equipset"],
        set: CommandSet::Retail,
        usage: "<number>",
        summary: "wear an equipment set",
        handler: equip_set_command,
    },
    Command {
        names: &["lockstyleset"],
        set: CommandSet::Retail,
        usage: "[number]",
        summary: "lock your style to an equipment set",
        handler: lock_style_set_command,
    },
    Command {
        names: &["lockstyle"],
        set: CommandSet::Retail,
        usage: "[on|off]",
        summary: "lock your style",
        handler: |c| {
            style_lock(match c.rest {
                "on" => StyleLockMode::On,
                "off" => StyleLockMode::Off,
                _ => StyleLockMode::Query,
            })
        },
    },
    Command {
        names: &["returntrust"],
        set: CommandSet::Retail,
        usage: "all|<name>",
        summary: "dismiss a Trust",
        handler: return_trust,
    },
    Command {
        names: &["returnfaith"],
        set: CommandSet::Retail,
        usage: "all|<name>",
        summary: "dismiss a Trust",
        handler: return_trust,
    },
    Command {
        names: &["macro"],
        set: CommandSet::Retail,
        usage: "book|set <number>",
        summary: "choose a macro book or set",
        handler: macro_palette,
    },
];

/// Owns the action shorthand words: registers
/// [`ACTION_SHORTHAND_COMMANDS`] with the shared dispatcher. The requests are
/// the ones the menus send, so the plugin adds no second sender. With this
/// plugin omitted the words are unclaimed.
pub struct ActionShorthandPlugin;

impl Plugin for ActionShorthandPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SlashCommandRegistry>();
        super::style_lock::add_style_lock_state(app);
        app.world_mut()
            .resource_mut::<SlashCommandRegistry>()
            .register("Action shorthand", ACTION_SHORTHAND_COMMANDS)
            .unwrap_or_else(|e| panic!("ActionShorthandPlugin: {e}"));
    }
}

/// The reference sends a named pet command as a job ability on the typed
/// target. It refused every form with no pet, no target argument, or a name
/// that is not one of the pet's commands.
fn pet_command(c: &SlashCtx) -> SlashOutcome {
    pet_ability_command(c, |vocabulary, facts, word| {
        vocabulary.pet_ability(word, facts.job, facts.pet)
    })
}

/// `/bstpet N` sends the pet's Nth ready move as `/pet` would send it by name.
fn bst_pet_command(c: &SlashCtx) -> SlashOutcome {
    pet_ability_command(c, |vocabulary, facts, word| {
        word.parse::<usize>()
            .ok()
            .and_then(|n| vocabulary.ready_move(n, facts.pet))
    })
}

fn pet_ability_command(
    c: &SlashCtx,
    resolve: impl Fn(&PetCommandVocabulary, AbilityFacts, &str) -> Option<u16>,
) -> SlashOutcome {
    if c.self_pet_targid.is_none() {
        return command_error(c);
    }
    let Some(vocabulary) = c.surface.pet_commands() else {
        return unsupported(c);
    };
    let args = split_command_args(c.rest);
    let ability_id = c
        .facts
        .abilities
        .zip(args.first())
        .and_then(|(facts, word)| resolve(vocabulary, facts, word));
    let Some(ability_id) = ability_id else {
        return command_error(c);
    };
    // A bare command opened no cursor in the reference: it printed the
    // command error.
    match resolve_command_target(&args[1..], c) {
        Ok(TargetArg::Resolved((target_id, target_index), _)) => {
            SlashOutcome::Command(AgentCommand::Action {
                target_id,
                target_index,
                kind: ActionKind::JobAbility {
                    ability_id: u32::from(ability_id),
                },
            })
        }
        Ok(TargetArg::Picker { .. }) | Err(_) => command_error(c),
    }
}

/// `/monsterskill <name> <target>` for a monipulator
/// (docs/event-work-monstrosity-landed-check-implement-084c-w437-20261225.json).
/// The reference refuses every form for a player who is not a monster. A name
/// without a target is unobserved and takes the command error.
fn monster_skill_command(c: &SlashCtx) -> SlashOutcome {
    let args = split_command_args(c.rest);
    let skill_id = c
        .facts
        .monster_skills
        .zip(args.first())
        .and_then(|(learned, word)| {
            learned
                .iter()
                .find(|(_, name)| name.eq_ignore_ascii_case(word))
        })
        .map(|(id, _)| *id);
    let Some(skill_id) = skill_id.filter(|_| args.len() > 1) else {
        return command_error(c);
    };
    if c.zone_id == Some(crate::view_native::text_input::monstrosity_edit::FERETORY_ZONE) {
        return SlashOutcome::Feedback(CommandFeedback::game_message(
            MessageResource::Errors,
            error_message::CANNOT_USE_HERE,
        ));
    }
    match resolve_command_target(&args[1..], c) {
        Ok(TargetArg::Resolved((target_id, target_index), _)) => {
            SlashOutcome::Command(AgentCommand::Action {
                target_id,
                target_index,
                kind: ActionKind::MonsterSkill {
                    skill_id: u32::from(skill_id),
                },
            })
        }
        Ok(TargetArg::Picker { narrow, .. }) => SlashOutcome::OpenSubTarget {
            action: kuluu_render::input_mode::SubTargetAction::MonsterSkill(skill_id),
            narrow,
        },
        Err(_) => command_error(c),
    }
}

/// A bare `/trade` offers to trade with the selected player. Every argument
/// form and a missing or non-player target prints nothing; the 2026-11-11
/// slash survey recorded those frames on kuluu-next-1fs.
fn parse_trade(c: &SlashCtx) -> SlashOutcome {
    if !c.rest.trim().is_empty() {
        return SILENT;
    }
    let Some(id) = c.current_target else {
        return SILENT;
    };
    let Some(target) = c.entities.iter().find(|e| e.id == id) else {
        return SILENT;
    };
    if target.kind != kuluu_snapshot::EntityKind::Pc || Some(id) == c.self_char_id {
        return SILENT;
    }
    SlashOutcome::TradeRequest { target_id: id }
}

/// The name selects the mount by its place in the install's table. The
/// reference sends the request without checking that the player owns the
/// mount; the server answers.
///
/// The player's state refuses a named mount before the name is read. The wait
/// after the last mount refuses the rows of the mount list alone
/// (docs/charts/chat-client-side-lines.md#refusals-of-the-magic-and-ability-lists).
fn parse_mount(c: &SlashCtx) -> SlashOutcome {
    let args = split_command_args(c.rest);
    if args.is_empty() {
        return command_error(c);
    }
    let state = [
        (c.facts.healing, error_message::WHILE_HEALING),
        (
            c.facts.on_chair || c.facts.own_status == ffxi_proto::decode::animation::SIT,
            error_message::WHILE_SITTING,
        ),
        (c.facts.mounted, error_message::WHILE_MOUNTED),
        (
            c.facts.own_status == LEGACY_FISHING_STATUS,
            error_message::WHILE_FISHING,
        ),
        (
            c.facts.own_status == ffxi_proto::decode::animation::SYNTH,
            error_message::DURING_SYNTHESIS,
        ),
        (c.facts.costume, error_message::WHILE_IN_COSTUME),
        (c.facts.in_mog_house, error_message::CANNOT_USE_HERE),
    ];
    if let Some((_, entry)) = state.into_iter().find(|(refuses, _)| *refuses) {
        return SlashOutcome::Feedback(CommandFeedback::game_message(
            MessageResource::Errors,
            entry,
        ));
    }
    let mount_id = args.first().and_then(|name| c.surface.mount_number(name));
    let (Some(mount_id), Some(target_id), Some(target_index)) = (
        mount_id,
        c.self_char_id,
        c.self_char_id
            .and_then(|id| c.entities.iter().find(|e| e.id == id))
            .map(|e| e.act_index),
    ) else {
        return command_error(c);
    };
    SlashOutcome::Command(AgentCommand::Action {
        target_id,
        target_index,
        kind: ActionKind::Mount { mount_id },
    })
}

fn style_lock(mode: StyleLockMode) -> SlashOutcome {
    SlashOutcome::Command(AgentCommand::StyleLock { mode })
}

/// The reference dismisses a Trust by sending action 0 with a one in the first
/// buffer word to the Trust's own id and index. `all` sends one per Trust in
/// one frame, the last party slot first.
/// With no Trust out `all` does nothing, and a name that is not in the party
/// is refused. A player's name is unobserved.
fn return_trust(c: &SlashCtx) -> SlashOutcome {
    let args = split_command_args(c.rest);
    let others = || c.party.iter().filter(|m| Some(m.id) != c.self_char_id);
    let release = |m: &kuluu_snapshot::PartyMember| {
        let act_index = c
            .entities
            .iter()
            .find(|e| e.id == m.id)
            .map_or(m.act_index, |e| e.act_index);
        AgentCommand::Action {
            target_id: m.id,
            target_index: act_index,
            kind: ActionKind::TrustRelease,
        }
    };
    match args.first().map(String::as_str) {
        // Engaged, the reference printed nothing for the bare command, solo and
        // in a party of two without Trusts.
        None if c.facts.attack_stance => SILENT,
        None => command_error(c),
        Some("all") => {
            let commands: Vec<_> = others()
                .filter(|m| is_trust_id(m.id))
                .map(release)
                .rev()
                .collect();
            if commands.is_empty() {
                SILENT
            } else {
                SlashOutcome::Commands(commands)
            }
        }
        Some(name) => match others().find(|m| {
            m.name
                .as_deref()
                .is_some_and(|n| n.eq_ignore_ascii_case(name))
        }) {
            None => command_error(c),
            Some(m) if is_trust_id(m.id) => SlashOutcome::Command(release(m)),
            Some(_) => unsupported(c),
        },
    }
}

/// Trusts spawn as zone-owned actors, so their ids carry the zone-actor bit
/// that no player id has.
fn is_trust_id(id: u32) -> bool {
    id >= 0x0100_0000
}

/// `book N` and `set N` switch the active macro palette without a chat line
/// (survey-485f-h23). A number past the last book or set wraps: book 43 is
/// book 3 and set 13 is set 3. Zero is a command error.
fn macro_palette(c: &SlashCtx) -> SlashOutcome {
    use kuluu_render::hud::macro_bar::{BOOKS, SETS_PER_BOOK};
    let args = split_command_args(c.rest);
    let wrapped = |count: u8| {
        let number = args.get(1)?.parse::<u32>().ok()?;
        u8::try_from(number.checked_sub(1)? % u32::from(count)).ok()
    };
    match args.first().map(String::as_str) {
        Some("book") => wrapped(BOOKS).map(|book| SlashOutcome::MacroPalette {
            book: Some(book),
            set: None,
        }),
        Some("set") => wrapped(SETS_PER_BOOK).map(|set| SlashOutcome::MacroPalette {
            book: None,
            set: Some(set),
        }),
        _ => None,
    }
    .unwrap_or_else(|| command_error(c))
}

/// Each Region Info map command opens its page directly, without a chat line.
pub(crate) const REGION_INFO_COMMANDS: &[Command] = &[
    Command {
        names: &["regionmap", "rmap"],
        set: CommandSet::Retail,
        usage: "",
        summary: "open the Conquest map",
        handler: |_| SlashOutcome::OpenProviderDirect {
            route: kuluu_render::hud::menu_navigation::MenuRoute::RegionInfo,
            page: kuluu_render::hud::conquest_map::CONQUEST_PAGE,
        },
    },
    Command {
        names: &["besiegemap", "bmap"],
        set: CommandSet::Retail,
        usage: "",
        summary: "open the Besieged map",
        handler: |_| SlashOutcome::OpenProviderDirect {
            route: kuluu_render::hud::menu_navigation::MenuRoute::RegionInfo,
            page: kuluu_render::hud::region_maps::RegionMap::Besieged.page(),
        },
    },
    Command {
        names: &["campaignmap", "cmap"],
        set: CommandSet::Retail,
        usage: "",
        summary: "open the Campaign map",
        handler: |_| SlashOutcome::OpenProviderDirect {
            route: kuluu_render::hud::menu_navigation::MenuRoute::RegionInfo,
            page: kuluu_render::hud::region_maps::RegionMap::Campaign.page(),
        },
    },
    Command {
        names: &["colonizationmap", "colmap"],
        set: CommandSet::Retail,
        usage: "",
        summary: "open the Colonization map",
        handler: |_| SlashOutcome::OpenProviderDirect {
            route: kuluu_render::hud::menu_navigation::MenuRoute::RegionInfo,
            page: kuluu_render::hud::region_maps::RegionMap::Colonization.page(),
        },
    },
];

pub(crate) const HELP_DESK_COMMANDS: &[Command] = &[Command {
    names: &["supportdesk"],
    set: CommandSet::Retail,
    usage: "",
    summary: "open Help Desk",
    handler: |_| SlashOutcome::OpenProviderDirect {
        route: kuluu_render::hud::menu_navigation::MenuRoute::HelpDesk,
        page: kuluu_render::hud::menu_navigation::MenuPageId::ROOT,
    },
}];

/// `/guide` and `/primer`, registered by `HelpDeskPagesPlugin`. They open the
/// Primer topic list directly, so the final close returns to the world.
pub(crate) const PRIMER_COMMANDS: &[Command] = &[Command {
    names: &["guide", "primer"],
    set: CommandSet::Retail,
    usage: "",
    summary: "open the Adventuring Primer",
    handler: |_| SlashOutcome::OpenProviderDirect {
        route: kuluu_render::hud::menu_navigation::MenuRoute::HelpDesk,
        page: crate::view_native::text_input::help_desk_pages::PRIMER_TOPICS,
    },
}];

/// `/fish`, registered by `FishingInputPlugin`. Omitting that plugin leaves
/// the word unclaimed.
pub(crate) const FISHING_COMMANDS: &[Command] = &[Command {
    names: &["fish"],
    set: CommandSet::Retail,
    usage: "",
    summary: "cast a line (drives the fishing mini-game)",
    handler: parse_fish,
}];

/// Resting, the reference refuses `/fish` with the healing line; engaged, it
/// prints nothing
/// (docs/command-sweep-targetpc-resting-engaged-paired-observations-implement-0e8f-w80-20261225.json).
/// It also prints nothing in the Mog House
/// (docs/command-sweep-npc-player-moghouse-paired-observations-implement-0e8f-w86-20261225.json).
/// All three come before the water check. The casting spots the reference
/// accepts are in docs/selbina-fishing-location-observations-20261120.json.
/// Unverified: that the reference sends nothing before it refuses. Check:
/// capture its packets while `/fish` is entered on dry ground.
fn parse_fish(c: &SlashCtx) -> SlashOutcome {
    if c.facts.healing {
        return status_menus::while_healing();
    }
    if c.facts.attack_stance || c.facts.in_mog_house {
        return SILENT;
    }
    SlashOutcome::FishingAttempt(c.fishing)
}

/// Registers [`FISHING_COMMANDS`] with the shared dispatcher, once.
pub(crate) fn register_fishing_commands(app: &mut App) {
    app.init_resource::<SlashCommandRegistry>();
    let mut registry = app.world_mut().resource_mut::<SlashCommandRegistry>();
    if registry.holds(FISHING_COMMANDS) {
        return;
    }
    registry
        .register("Fishing", FISHING_COMMANDS)
        .unwrap_or_else(|e| panic!("fishing commands: {e}"));
}

/// `/keyitem`, registered by `KeyItemsMenuPlugin`. The reference opens the
/// key-item window on Temporary Key Items with no chat line
/// (docs/slash-command-november-retrial-observations.json row /keyitem).
pub(crate) const KEY_ITEM_COMMANDS: &[Command] = &[Command {
    names: &["keyitem"],
    set: CommandSet::Retail,
    usage: "",
    summary: "open Key Items",
    handler: |_| SlashOutcome::OpenKeyItems,
}];

/// Registers [`KEY_ITEM_COMMANDS`] with the shared dispatcher, once.
pub(crate) fn register_key_item_commands(app: &mut App) {
    app.init_resource::<SlashCommandRegistry>();
    let mut registry = app.world_mut().resource_mut::<SlashCommandRegistry>();
    if registry.holds(KEY_ITEM_COMMANDS) {
        return;
    }
    registry
        .register("Key Items", KEY_ITEM_COMMANDS)
        .unwrap_or_else(|e| panic!("key item commands: {e}"));
}

/// `/quest`, registered by `QuestsMenuPlugin`. The reference opens the Quests
/// window root with no chat line, and one Escape returns to the world.
pub(crate) const QUEST_COMMANDS: &[Command] = &[Command {
    names: &["quest"],
    set: CommandSet::Retail,
    usage: "",
    summary: "open Quests",
    handler: |_| SlashOutcome::OpenProviderDirect {
        route: kuluu_render::hud::menu_navigation::MenuRoute::Quests,
        page: kuluu_render::hud::menu_navigation::MenuPageId::ROOT,
    },
}];

/// Registers [`QUEST_COMMANDS`] with the shared dispatcher, once.
pub(crate) fn register_quest_commands(app: &mut App) {
    app.init_resource::<SlashCommandRegistry>();
    let mut registry = app.world_mut().resource_mut::<SlashCommandRegistry>();
    if registry.holds(QUEST_COMMANDS) {
        return;
    }
    registry
        .register("Quests", QUEST_COMMANDS)
        .unwrap_or_else(|e| panic!("quest commands: {e}"));
}

/// `/mission`, registered by `MissionJournalPlugin`. The reference opens the
/// player's own nation page, not the category list, and one Escape returns to
/// the world.
pub(crate) const MISSION_COMMANDS: &[Command] = &[Command {
    names: &["mission"],
    set: CommandSet::Retail,
    usage: "",
    summary: "open Missions",
    handler: |_| SlashOutcome::OpenOwnNationMissions,
}];

/// Registers [`MISSION_COMMANDS`] with the shared dispatcher, once.
pub(crate) fn register_mission_commands(app: &mut App) {
    app.init_resource::<SlashCommandRegistry>();
    let mut registry = app.world_mut().resource_mut::<SlashCommandRegistry>();
    if registry.holds(MISSION_COMMANDS) {
        return;
    }
    registry
        .register("Missions", MISSION_COMMANDS)
        .unwrap_or_else(|e| panic!("mission commands: {e}"));
}

/// Owns party slash input: registers [`PARTY_COMMANDS`] with the shared
/// dispatcher. Submission order is the dispatcher's: one command per line.
pub struct PartyInteractionPlugin;

impl Plugin for PartyInteractionPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SlashCommandRegistry>();
        app.world_mut()
            .resource_mut::<SlashCommandRegistry>()
            .register("Party", PARTY_COMMANDS)
            .unwrap_or_else(|e| panic!("PartyInteractionPlugin: {e}"));
    }
}

#[cfg(feature = "enhanced-targetname")]
const NPC_TARGET_KINDS: [kuluu_snapshot::EntityKind; 3] = [
    kuluu_snapshot::EntityKind::Npc,
    kuluu_snapshot::EntityKind::Mob,
    kuluu_snapshot::EntityKind::Pet,
];

fn extension_text(text: String) -> SlashOutcome {
    SlashOutcome::Feedback(CommandFeedback::ExtensionText(text))
}

/// The reference prints nothing and does nothing.
const SILENT: SlashOutcome = SlashOutcome::Feedback(CommandFeedback::Silent);

/// The reference's refusal of a line it cannot use.
fn command_error(c: &SlashCtx) -> SlashOutcome {
    SlashOutcome::Feedback(CommandFeedback::CommandError {
        echo: c.line.to_owned(),
    })
}

/// `/equipset N [echo]` names a set from 1 to 200. The apply step checks the
/// stored set, so a set whose page has no file gets the command error.
fn equip_set_command(c: &SlashCtx) -> SlashOutcome {
    let mut words = c.rest.split_whitespace();
    let set = words
        .next()
        .and_then(|w| w.parse::<usize>().ok())
        .filter(|n| (1..=kuluu_render::hud::equip_set::SET_COUNT).contains(n));
    let echo = match words.next() {
        None => Some(false),
        Some(w) if w.eq_ignore_ascii_case("echo") => Some(true),
        Some(_) => None,
    };
    match (set, echo, words.next()) {
        (Some(n), Some(echo), None) => SlashOutcome::EquipSet {
            set: u8::try_from(n - 1).unwrap_or(0),
            echo,
            line: c.line.to_owned(),
        },
        _ => command_error(c),
    }
}

/// Bare `/lockstyleset` asks for the set the server holds; a number takes the
/// style from that saved equipment set.
fn lock_style_set_command(c: &SlashCtx) -> SlashOutcome {
    let mut words = c.rest.split_whitespace();
    let Some(first) = words.next() else {
        return style_lock(StyleLockMode::Set);
    };
    let set = first
        .parse::<usize>()
        .ok()
        .filter(|n| (1..=kuluu_render::hud::equip_set::SET_COUNT).contains(n));
    match (set, words.next()) {
        (Some(n), None) => SlashOutcome::LockStyleSet {
            set: u8::try_from(n - 1).unwrap_or(0),
            line: c.line.to_owned(),
        },
        _ => command_error(c),
    }
}

/// A retail command Kuluu answers only in part. The reference output for the
/// missing form is unknown, so the player sees nothing and the log names the
/// command.
/// That reference output is unverified.
fn unsupported(c: &SlashCtx) -> SlashOutcome {
    SlashOutcome::Feedback(CommandFeedback::Unimplemented {
        feature: format!("/{}", c.cmd),
    })
}

const COMMANDS: &[(&str, &[Command])] = &[
    (
        "Help",
        &[Command {
            names: EXTENSION_HELP_NAMES,
            set: CommandSet::Core,
            usage: "",
            summary: "list Kuluu's own commands",
            handler: |c| {
                extension_text(render_help_with(c.surface, c.registry, Surface::Extension))
            },
        }],
    ),
    (
        "Session",
        &[
            Command {
                names: &["logout"],
                set: CommandSet::Retail,
                usage: "[on|off]",
                summary: "request logout (30s LeaveGame timer)",

                handler: |c| parse_reqlogout(c, false),
            },
            Command {
                names: &["shutdown"],
                set: CommandSet::Retail,
                usage: "[on|off]",
                summary: "request shutdown (LeaveGame, then close)",
                handler: |c| parse_reqlogout(c, true),
            },
            Command {
                names: &["exit"],
                set: CommandSet::Core,
                usage: "",
                summary: "request shutdown and close the window now",
                handler: |_| SlashOutcome::Quit,
            },
        ],
    ),
    (
        "Debug & Tooling",
        &[
            Command {
                names: &["snapshot"],
                set: CommandSet::Agent,
                usage: "",
                summary: "emit a one-shot scene snapshot",
                handler: |_| SlashOutcome::Command(AgentCommand::Snapshot),
            },
            Command {
                names: &["zonechange", "rzc"],
                set: CommandSet::Agent,
                usage: "<id>",
                summary: "request zone change (debug)",
                handler: |c| parse_zone_change(c.rest),
            },
            Command {
                names: &["agent"],
                set: CommandSet::Agent,
                usage: "<pause|resume|status>",
                summary: "human-in-control flag for agent commands",
                handler: |c| parse_agent(c.rest),
            },
            Command {
                names: &["keybinds", "keybind", "binds"],
                set: CommandSet::Dev,
                usage: "<preset|list|reset>",
                summary: "manage keybind presets",
                handler: |c| parse_keybinds(c.rest),
            },
        ],
    ),
];

/// The two surfaces list separately: `/?` answers about the client the player
/// installed, and says where the rest lives. Retail entries also list their
/// other spellings, which come from the install's table: a retail command's
/// other spellings are the install's answer, not ours.
#[cfg(test)]
fn render_help(surface: &CommandSurface, which: Surface) -> String {
    render_help_with(surface, &all_plugin_commands(), which)
}

fn render_help_with(
    surface: &CommandSurface,
    registry: &SlashCommandRegistry,
    which: Surface,
) -> String {
    let mut out = String::from(match which {
        Surface::Retail => "=== Retail commands ===",
        Surface::Extension => "=== Kuluu commands ===",
    });
    for (category, entries) in COMMANDS.iter().chain(registry.groups.iter()) {
        let listed: Vec<&Command> = entries
            .iter()
            .filter(|e| listed_on(e, surface, which))
            .collect();
        if listed.is_empty() {
            continue;
        }
        out.push_str("\n[");
        out.push_str(category);
        out.push(']');
        for entry in listed {
            out.push_str("\n  ");
            for (i, name) in entry.names.iter().enumerate() {
                if i > 0 {
                    out.push_str(" | ");
                }
                out.push_str(entry.prefix());
                out.push_str(name);
                if !entry.set.is_retail() {
                    continue;
                }
                for alias in surface.alias_group(name).into_iter().filter(|a| a != name) {
                    out.push_str(" | /");
                    out.push_str(alias);
                }
            }
            if !entry.usage.is_empty() {
                out.push(' ');
                out.push_str(entry.usage);
            }
            out.push_str(" -- ");
            out.push_str(entry.summary);
        }
    }
    if which == Surface::Retail {
        out.push_str("\nKuluu's own commands are typed with ");
        out.push_str(EXTENSION_PREFIX);
        out.push_str(" -- see ");
        out.push_str(EXTENSION_PREFIX);
        out.push_str(EXTENSION_HELP_NAMES[0]);
    }
    out
}

fn listed_on(entry: &Command, surface: &CommandSurface, which: Surface) -> bool {
    match which {
        Surface::Retail => entry.set.is_retail(),
        Surface::Extension => {
            !entry.set.is_retail()
                && (is_extension_help(entry) || surface.enabled.is_enabled(entry.set))
        }
    }
}

fn is_extension_help(entry: &Command) -> bool {
    !entry.set.is_retail() && entry.names == EXTENSION_HELP_NAMES
}

#[derive(Debug, Clone)]
pub enum SlashOutcome {
    /// The menu owner waits for server acceptance before showing the engaged command list.
    AttackOnCurrentTarget {
        target_id: u32,
    },
    SendChatChannel {
        channel: kuluu_render::input_mode::ChatComposeChannel,
        text: String,
    },
    /// `/linkshellmes` and `/linkshell2mes`. The linkshell item in the slot
    /// decides the answer, so the apply step resolves it. `slot` is zero-based.
    LinkshellMessage {
        slot: usize,
        line: String,
    },
    /// `/equipset`: wear zero-based stored set `set`. The apply step answers
    /// a set with no page file with the command error that echoes `line`.
    EquipSet {
        set: u8,
        echo: bool,
        line: String,
    },
    /// `/lockstyleset N`: lock the style to zero-based stored set `set`. The
    /// apply step answers a set with no page file with the command error that
    /// echoes `line`.
    LockStyleSet {
        set: u8,
        line: String,
    },
    /// `/macro book N` or `/macro set N`: switch the active zero-based book
    /// and/or set, saving the old set and reading the new file.
    MacroPalette {
        book: Option<u8>,
        set: Option<u8>,
    },
    /// The make words. A held shell makes the pearl; otherwise the command is silent.
    LinkshellMake {
        slot: usize,
        number: u8,
    },
    Command(AgentCommand),
    Commands(Vec<AgentCommand>),
    /// A command whose line the client prints itself as it sends.
    CommandWithFeedback {
        command: AgentCommand,
        feedback: CommandFeedback,
    },

    FishingAttempt(kuluu_render::fishing_spot::FishingGate),

    SetTarget(Option<u32>),

    /// `/trade` on the selected player; the trade owner sends the offer.
    TradeRequest {
        target_id: u32,
    },

    /// `/lockon`: toggle the camera lock on the selected target, as the H key does.
    ToggleLockOn,

    /// `/focustarget`: change the focus, if it changes, and print the line.
    FocusTarget {
        change: Option<crate::view_native::focus_target::FocusChange>,
        feedback: CommandFeedback,
    },

    Quit,
    /// What the command prints. A command can also act and print nothing.
    Feedback(CommandFeedback),
    /// A `/echo` line for the local chat log; no command leaves the client.
    Echo(String),
    PlayBgm {
        track_id: u16,
    },

    PlaySfx {
        se_id: u32,
    },

    ToggleNavmesh(Option<bool>),

    /// `/automove`: latch auto-run when the player is moving.
    AutoMove,

    SetSitStance(SitToggle),

    ApplyKeybinds(KeybindUpdate),

    /// The Map window, opened with no parent menu.
    OpenMap,
    /// Opens the Key Items categories as their own menu, so one Escape
    /// returns to the world.
    OpenKeyItems,
    /// `/mission`: the page of the nation the mission log names.
    OpenOwnNationMissions,

    /// Silent parentless provider entry; the host bridge validates current ownership and page readiness.
    OpenProviderDirect {
        route: kuluu_render::hud::menu_navigation::MenuRoute,
        page: kuluu_render::hud::menu_navigation::MenuPageId,
    },

    /// A storage container command; the storage window's owner answers it.
    OpenStorage(StorageCommandIssued),

    /// `/mailbox` or `/deliverybox`; the Delivery Box owner answers it.
    OpenDeliveryBox(DeliveryBoxCommandIssued),

    /// `/friendlist`: the Friend List window, opened from the world.
    OpenFriendList,

    /// `/blacklist`: the Blacklist window, opened from the world.
    OpenBlacklist,

    /// A player search command; the player search owner sends it.
    PlayerSearch(crate::view_native::text_input::PlayerSearchSubmit),

    /// The action wants retail's sub-target cursor: `<st>` and its narrowed
    /// forms, or an action typed with no target argument.
    /// Unverified: no tracked record that all of these open retail's cursor.
    OpenSubTarget {
        action: kuluu_render::input_mode::SubTargetAction,
        /// A token filter (`<stpc>` etc.) applied alongside the action's TARGETTYPE mask.
        narrow: Option<ffxi_vocab::valid_target::TargetFlags>,
    },

    /// The line's target argument is a sub-target token with no pick yet.
    /// The text-token owner holds the line and sends it again after the pick.
    HoldForSubTarget {
        /// The token's filter, as in [`SlashOutcome::OpenSubTarget`].
        narrow: Option<ffxi_vocab::valid_target::TargetFlags>,
    },

    /// Dev-only (the `/widescan` command is gated to debug builds); the
    /// retail-faithful path is the Map screen's Wide Scan submenu (unverified).
    #[cfg(debug_assertions)]
    Widescan,

    NavInfo,

    AgentControl(AgentControlOp),

    LoadMmb {
        file_id: u32,
        chunk_idx: usize,
        world_pos: WireVec3,

        entity_id: Option<u32>,
    },

    LoadMzb {
        file_id: u32,
        chunk_idx: Option<usize>,
        world_pos: WireVec3,
    },

    SubArea {
        op: SubAreaOp,
        self_pos: WireVec3,
    },

    SetDrawDistance(DrawDistanceOp),

    SetZoneGeom(Option<kuluu_render::dat_mzb::ZoneGeomMode>),

    SetCameraCollisionSource(Option<kuluu_render::dat_mzb::CameraCollisionSource>),

    SetDevHud(Option<bool>),

    SetDebugChat(Option<bool>),

    SetNetStatus(Option<bool>),

    SetNoClip(Option<bool>),

    SetVanaClock(Option<bool>),

    /// The reference `/clock`: print the Vana'diel and Earth time lines.
    ClockQuery,

    /// `Some(scale)` sets the 3D render scale (0.25-2.0); `None` reports it.
    SetRenderScale(Option<f32>),

    SetZoneLines(ZoneLineOp),

    SetLights(LightsOp),

    SetMinimap(MinimapOp),

    /// A client option command, answered by the option commands plugin.
    ClientOption(crate::view_native::client_options::OptionRequest),

    Overlay(OverlayOp),

    SetTargetFps(Option<u32>),

    /// `/chatmode <mode>`: the channel plain chat lines go to.
    SetChatMode(kuluu_render::input_mode::ChatComposeChannel),

    SetCaptureMode(Option<bool>),

    DebugHeights,

    /// Chat-report the look -> file-id -> DAT -> mesh -> texture chain for
    /// self (or the current target), so a field "no head" report is
    /// diagnosable from a screenshot (kuluu-39fi).
    ActorDiag {
        use_target: bool,
    },

    Screenshot {
        path: Option<String>,
    },

    EndCutscene {
        event_num: Option<u16>,
    },

    SetWeatherClient(kuluu_snapshot::Weather),

    CopyToasts {
        n: usize,
    },
}

const START_ZONE_CUTSCENE: &[(u16, u16)] = &[
    (235, 0),
    (234, 1),
    (236, 1),
    (231, 535),
    (230, 503),
    (232, 500),
    (238, 531),
    (241, 367),
    (240, 305),
];

pub(crate) fn start_zone_cutscene(zone_id: u16) -> Option<u16> {
    START_ZONE_CUTSCENE
        .iter()
        .find_map(|&(z, csid)| (z == zone_id).then_some(csid))
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DrawDistanceOp {
    Show,
    SetWorld(f32),
    SetMob(f32),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MinimapOp {
    Status,

    Show,

    Hide,

    Toggle,

    ModeTopDown,

    ModeRetail,

    ModeAuto,

    SetCull(f32),

    ZoomIn,

    ZoomOut,

    ZoomFit,

    ZoomSet(f32),

    ZoomReset,
}

/// `/overlay` verbs. The list is the DAT search path private servers ship their
/// client changes in; see `ffxi_dat::discover_overlays`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OverlayOp {
    /// Report the active list and where it came from.
    List,
    /// Append a directory and persist the result as an override.
    Add(std::path::PathBuf),
    /// Drop the 1-based entry `n` from the active list and persist.
    Remove(usize),
    /// Persist an empty list -- the way to run a private-server install with the
    /// server's overlays off, which is distinct from `Reset`.
    Clear,
    /// Forget the override and go back to what discovery finds.
    Reset,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SitToggle {
    Toggle,

    On,

    Off,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgentControlOp {
    Pause,

    Resume,

    Status,
}

#[derive(Debug, Clone, PartialEq)]
pub enum KeybindUpdate {
    Preset(Preset),

    Reset,

    List,
}

/// Parses a typed slash command and runs it. Retail dispatches on the
/// command id, so a handler is reached by the long form whichever alias was
/// typed; with no table the typed word stands in, which still reaches every
/// long form.
/// That retail dispatches on the id is unverified.
/// Every plugin-provided group, for tests of the full command set.
#[cfg(test)]
pub(crate) fn all_plugin_commands() -> SlashCommandRegistry {
    let mut registry = SlashCommandRegistry::default();
    registry.register("Party", PARTY_COMMANDS).unwrap();
    registry.register("Fishing", FISHING_COMMANDS).unwrap();
    registry.register("Key Items", KEY_ITEM_COMMANDS).unwrap();
    registry.register("Help Desk", HELP_DESK_COMMANDS).unwrap();
    registry.register("Options", OPTION_COMMANDS).unwrap();
    registry
        .register("Social status", SOCIAL_STATUS_COMMANDS)
        .unwrap();
    registry.register("Storage", STORAGE_COMMANDS).unwrap();
    registry.register("Mog House", MOG_HOUSE_COMMANDS).unwrap();
    registry.register_gate(layout_gate);
    registry
        .register("Action shorthand", ACTION_SHORTHAND_COMMANDS)
        .unwrap();
    registry.register("Item actions", item::COMMANDS).unwrap();
    registry.register("Search", SEARCH_COMMANDS).unwrap();
    registry
        .register("Friend List", FRIEND_LIST_COMMANDS)
        .unwrap();
    registry.register("Blacklist", BLACKLIST_COMMANDS).unwrap();
    registry
        .register("Status & Menus", STATUS_MENU_COMMANDS)
        .unwrap();
    registry.register("Information", INFO_COMMANDS).unwrap();
    registry
        .register("Combat & Targeting", COMBAT_COMMANDS)
        .unwrap();
    registry
        .register("Movement & Navigation", MOVEMENT_COMMANDS)
        .unwrap();
    registry.register("Chat", CHAT_COMMANDS).unwrap();
    registry.register("Emotes", EMOTE_COMMANDS).unwrap();
    registry
        .register("Debug & Tooling", DIAGNOSTICS_COMMANDS)
        .unwrap();
    registry
}

#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub fn parse_slash(
    buffer: &str,
    surface: &CommandSurface,
    entities: &[WireEntity],
    self_pos: WireVec3,
    current_target: Option<u32>,
    zone_id: Option<u16>,
    self_char_id: Option<u32>,
    party: &[kuluu_snapshot::PartyMember],
    fishing: kuluu_render::fishing_spot::FishingGate,
    battle_target: Option<u32>,
    self_pet_targid: Option<u16>,
) -> SlashOutcome {
    parse_slash_with(
        buffer,
        &all_plugin_commands(),
        surface,
        entities,
        self_pos,
        current_target,
        zone_id,
        self_char_id,
        party,
        fishing,
        battle_target,
        self_pet_targid,
        SlashFacts::default(),
    )
}

#[allow(clippy::too_many_arguments)]
pub fn parse_slash_with(
    buffer: &str,
    registry: &SlashCommandRegistry,
    surface: &CommandSurface,
    entities: &[WireEntity],
    self_pos: WireVec3,
    current_target: Option<u32>,
    zone_id: Option<u16>,
    self_char_id: Option<u32>,
    party: &[kuluu_snapshot::PartyMember],
    fishing: kuluu_render::fishing_spot::FishingGate,
    battle_target: Option<u32>,
    self_pet_targid: Option<u16>,
    facts: SlashFacts,
) -> SlashOutcome {
    let Some(typed) = command_surface::classify(buffer) else {
        return SILENT;
    };

    let word = match typed.surface {
        Surface::Retail => surface.canonical(&typed.word).to_owned(),
        Surface::Extension => typed.word.clone(),
    };

    let mut facts = facts;
    if typed.surface == Surface::Retail {
        if facts.sub_target_open
            && surface
                .class_for(&word)
                .is_some_and(|class| !class.runs_over_cursor())
        {
            return SlashOutcome::Feedback(CommandFeedback::game_message(
                MessageResource::Errors,
                error_message::ON_SELECTED_SUB_TARGET,
            ));
        }
        match registry.ruling(&word, &facts) {
            Some(GateRuling::Refuse(entry)) => {
                return SlashOutcome::Feedback(CommandFeedback::game_message(
                    MessageResource::Errors,
                    entry,
                ));
            }
            Some(GateRuling::Silent) => return SILENT,
            Some(GateRuling::CommandError) => {
                return SlashOutcome::Feedback(CommandFeedback::CommandError {
                    echo: buffer.to_owned(),
                });
            }
            Some(GateRuling::Run) => facts.in_event = false,
            None => {}
        }
        if let Some(entry) = state_refusal(surface, &word, &facts)
            .or_else(|| screen_refusal(&word, &facts))
            .or_else(|| alter_ego_party_refusal(&word, party, self_char_id))
        {
            return SlashOutcome::Feedback(CommandFeedback::game_message(
                MessageResource::Errors,
                entry,
            ));
        }
    }

    let ctx = SlashCtx {
        line: buffer,
        cmd: &word,
        surface,
        registry,
        rest: typed.rest,
        entities,
        self_pos,
        current_target,
        zone_id,
        self_char_id,
        party,
        fishing,
        battle_target,
        self_pet_targid,
        facts,
    };

    match typed.surface {
        Surface::Retail => dispatch_retail(surface, &word, &ctx),
        Surface::Extension => dispatch_extension(surface, typed.owner, &word, &ctx),
    }
}

fn parse_party_command(c: &SlashCtx) -> SlashOutcome {
    let mut args = c.rest.split_whitespace();
    let operation = args.next().unwrap_or_default();
    let name = args.next();
    // Kick, leader and looter take the first name and ignore later words. The
    // reference sends them for any name. With no name it prints the spelling
    // line before the command error.
    let named: Option<fn(String) -> AgentCommand> = if operation.eq_ignore_ascii_case("kick") {
        Some(|name| AgentCommand::PartyKick { name })
    } else if operation.eq_ignore_ascii_case("leader") {
        Some(|name| AgentCommand::PartyLeader { name })
    } else if operation.eq_ignore_ascii_case("looter") {
        Some(|name| AgentCommand::PartyQuartermaster { name })
    } else {
        None
    };
    if let Some(command) = named {
        return named_member_command(c, name, command);
    }
    if args.next().is_none() {
        if operation.eq_ignore_ascii_case("add") {
            if let Some(name) = name {
                return SlashOutcome::Command(AgentCommand::PartyInvite { name: name.into() });
            }
        } else if name.is_none() {
            if operation.eq_ignore_ascii_case("leave") {
                return SlashOutcome::Command(AgentCommand::PartyLeave);
            }
            if operation.eq_ignore_ascii_case("breakup") {
                return SlashOutcome::Command(AgentCommand::PartyBreakup);
            }
        }
    }
    // The reference prints nothing for a form it does not act on.
    SILENT
}

fn parse_party_response(rest: &str, accept: bool) -> SlashOutcome {
    // With a trailing word the reference printed nothing; whether it answers
    // a pending invitation then is unobserved, so nothing is sent.
    if rest.trim().is_empty() {
        SlashOutcome::Command(AgentCommand::PartyRespond { accept })
    } else {
        SILENT
    }
}

/// Retail commands the reference leaves available while an event frame is
/// up, for a surface without the install's command classes. Chat channels stay
/// open with the chat line; `/logout`, `/attack` and the canned emotes
/// (`/wave`) print message 67 and leave the event open.
const EVENT_ALLOWED_COMMANDS: &[&str] = &[
    "echo",
    "say",
    "yell",
    "party",
    "shout",
    "linkshell",
    "linkshell2",
    "assistj",
    "aj",
    "assiste",
    "ae",
    "unity",
    "tell",
    "emote",
];

/// The line that refuses a command in the player's present state, before its
/// handler runs. The install's command table says which states each command
/// allows; a word without a class is left to the word lists below
/// (docs/charts/chat-client-side-lines.md).
fn state_refusal(surface: &CommandSurface, word: &str, facts: &SlashFacts) -> Option<u16> {
    let class = surface.class_for(word)?;
    // A typed `/shutdown` closed the reference while K.O.
    if facts.unconscious && word != "shutdown" && !class.runs_while_unconscious() {
        return Some(error_message::WHILE_UNCONSCIOUS);
    }
    let mount_stops = facts.mounted && !class.runs_while_mounted();
    let held = facts.in_event || facts.charmed || facts.fishing;
    let held_stops = held && !class.runs_while_held();
    if !mount_stops && !held_stops {
        return None;
    }
    // The client names the mount first, whichever state stopped the command.
    Some(if facts.mounted {
        error_message::WHILE_MOUNTED
    } else if facts.own_status == LEGACY_FISHING_STATUS {
        error_message::WHILE_FISHING
    } else if facts.charmed {
        error_message::WHILE_CHARMED
    } else {
        error_message::NOT_AT_THIS_TIME
    })
}

/// The line of the words that name the screen they cannot run over: a trade with
/// a player, and either side of the Delivery Box.
fn screen_refusal(word: &str, facts: &SlashFacts) -> Option<u16> {
    use kuluu_snapshot::DeliveryBoxNo;
    match word {
        "makelinkshell" | "makelinkshell2" => facts.trading.then_some(error_message::WHILE_TRADING),
        "logout" | "shutdown" => facts.delivery_box.map(|box_no| match box_no {
            DeliveryBoxNo::Outgoing => error_message::WHILE_SENDING_DELIVERY,
            DeliveryBoxNo::Incoming => error_message::WHILE_CHECKING_DELIVERY,
        }),
        _ => None,
    }
}

/// The only fishing status byte that takes the fishing line. The other fishing
/// bytes take the line of an event.
const LEGACY_FISHING_STATUS: u8 = 6;

/// The party words the client refuses to a player whose party holds alter egos
/// and nobody else.
const REFUSED_WITH_ONLY_ALTER_EGOS: &[&str] = &[
    "partycmd",
    "alliancecmd",
    "join",
    "decline",
    "invite",
    "autogroup",
];

fn alter_ego_party_refusal(
    word: &str,
    party: &[kuluu_snapshot::PartyMember],
    self_char_id: Option<u32>,
) -> Option<u16> {
    if !REFUSED_WITH_ONLY_ALTER_EGOS.contains(&word) {
        return None;
    }
    let mut others = party
        .iter()
        .filter(|member| Some(member.id) != self_char_id)
        .peekable();
    (others.peek().is_some() && others.all(|member| is_trust_id(member.id)))
        .then_some(error_message::NOT_AUTHORIZED)
}

/// The answer without the install's command classes: an event-locked player
/// gets message 67 for every retail command outside [`EVENT_ALLOWED_COMMANDS`].
/// Reference observation for `/logout` and `/attack` only:
/// docs/npc-talk-refusals-and-event-commands-paired-observations-implement-2660-w40-20261219.json.
fn refused_during_event(word: &str, ctx: &SlashCtx) -> bool {
    ctx.facts.in_event
        && ctx.surface.class_for(word).is_none()
        && !EVENT_ALLOWED_COMMANDS.contains(&word)
}

/// Commands the reference refuses with the healing line while resting, bare or
/// with arguments, before it reads the arguments, the target or the battle state.
/// Read with arguments: `/item`, `/magic`, `/jobability`, `/weaponskill` and
/// `/pet`. `/monsterskill`, `/ninjutsu`, `/song` and `/bstpet` were read bare only;
/// their argument forms follow the same rule unobserved.
const REFUSED_WHILE_HEALING: &[&str] = &[
    "item",
    "magic",
    "weaponskill",
    "monsterskill",
    "ninjutsu",
    "song",
    "jobability",
    "pet",
    "bstpet",
];

fn refused_while_healing(word: &str, ctx: &SlashCtx) -> bool {
    ctx.facts.healing && REFUSED_WHILE_HEALING.contains(&word)
}

fn dispatch_retail(surface: &CommandSurface, word: &str, ctx: &SlashCtx) -> SlashOutcome {
    if let Some(command) =
        commands(ctx.registry).find(|c| c.set.is_retail() && c.names.contains(&word))
    {
        if refused_during_event(word, ctx) {
            return not_at_this_time();
        }
        if refused_while_healing(word, ctx) {
            return status_menus::while_healing();
        }
        return (command.handler)(ctx);
    }
    // Every emote is a command of its own (/wave, /bow, ...). The scraped names
    // come from LSB's enum, which spells some of them differently from the
    // client (Yes for /nod, Goodbye for /farewell), so the whole alias group is
    // tried rather than just the word.
    if let Some(outcome) = canned_emote(surface, word, ctx) {
        return outcome;
    }
    retail_miss(surface, ctx)
}

/// Retail commands without a handler that the reference refuses when typed
/// with no argument (docs/command-sweep-20261111.json). Remove a name when its
/// command gains a handler.
const BARE_COMMAND_ERRORS: &[&str] = &["befriend", "mailbox", "seacom", "deliverybox", "sendpost"];

/// A `/word` no handler claimed. The reference prints nothing for a word it
/// does not know (docs/command-feedback-observations.json). Kuluu adds two
/// lines of its own: one for a retail command it has not built, and one that
/// points at the extension surface while the set owning the word is enabled.
fn retail_miss(surface: &CommandSurface, ctx: &SlashCtx) -> SlashOutcome {
    let word = ctx.cmd;
    if surface.id_for(word).is_some() {
        if refused_during_event(word, ctx) {
            return not_at_this_time();
        }
        // `/sendpost` refuses before the own house record, with or without an argument
        // (docs/charts/slash-commands-mog-house-words.md).
        let awaits_record = word == "sendpost" && ctx.facts.house_record_pending;
        return if awaits_record || (ctx.rest.is_empty() && BARE_COMMAND_ERRORS.contains(&word)) {
            command_error(ctx)
        } else {
            unsupported(ctx)
        };
    }
    match commands(ctx.registry).find(|c| !c.set.is_retail() && c.names.contains(&word)) {
        Some(command) if surface.enabled.is_enabled(command.set) => extension_text(format!(
            "unknown command: /{word} -- did you mean {EXTENSION_PREFIX}{word}?"
        )),
        _ => SILENT,
    }
}

fn dispatch_extension(
    surface: &CommandSurface,
    owner: Option<&str>,
    word: &str,
    ctx: &SlashCtx,
) -> SlashOutcome {
    if let Some(owner) = owner.filter(|o| !o.eq_ignore_ascii_case(FIRST_PARTY_OWNER)) {
        return extension_text(format!("{EXTENSION_PREFIX}{owner}: no such owner"));
    }
    match commands(ctx.registry).find(|c| !c.set.is_retail() && c.names.contains(&word)) {
        Some(command) if is_extension_help(command) || surface.enabled.is_enabled(command.set) => {
            (command.handler)(ctx)
        }
        Some(command) => extension_text(format!(
            "{EXTENSION_PREFIX}{word}: the {} command set is off",
            command.set.word()
        )),
        None => extension_text(format!("unknown command: {EXTENSION_PREFIX}{word}")),
    }
}

/// Resolve the emote target: the currently selected entity, or untargeted.
fn emote_target(ctx: &SlashCtx) -> (Option<u32>, Option<u16>) {
    let ent = ctx
        .current_target
        .and_then(|id| ctx.entities.iter().find(|e| e.id == id));
    (ent.map(|e| e.id), ent.map(|e| e.act_index))
}

/// `[motion|text]` trailing argument -> EmoteMode (default All; XiPackets
/// client 0x005D: 'motion' -> 2, 'text' -> 1).
fn parse_emote_mode(arg: &str) -> Option<u8> {
    use ffxi_proto::map::emote::mode;
    match arg {
        "" => Some(mode::ALL),
        "motion" => Some(mode::MOTION),
        "text" => Some(mode::TEXT),
        _ => None,
    }
}

/// The reference waves for `/wave zzz`, so a word that is not a mode counts
/// as no word (docs/command-feedback-observations.json).
///
/// A sub-target token ahead of the mode holds the line for the cursor, and the
/// pick is the emote's target whatever the main target is
/// (docs/scorecard-unverified-rows-implement-084c-w540-20261225.json).
fn emote_outcome(ctx: &SlashCtx, emote_id: u8, mode_arg: &str, param: u16) -> SlashOutcome {
    let mut words = mode_arg.split_whitespace();
    let (mode_arg, (target_id, target_index)) = match words.next().and_then(sub_target_token) {
        Some(narrow) => {
            let Some(pick) = ctx.facts.sub_target_pick else {
                return SlashOutcome::HoldForSubTarget { narrow };
            };
            let Some(ent) = ctx.entities.iter().find(|e| e.id == pick) else {
                return SILENT;
            };
            (
                words.next().unwrap_or(""),
                (Some(ent.id), Some(ent.act_index)),
            )
        }
        None => (mode_arg, emote_target(ctx)),
    };
    let mode = parse_emote_mode(mode_arg).unwrap_or(ffxi_proto::map::emote::mode::ALL);
    SlashOutcome::Command(AgentCommand::Emote {
        emote_id,
        mode,
        param,
        target_id,
        target_index,
    })
}

/// The refusal for a command the reference blocks while an event frame is up
/// (`docs/event-chat-over-message-observations-20261219.json`).
fn not_at_this_time() -> SlashOutcome {
    SlashOutcome::Feedback(CommandFeedback::game_message(
        MessageResource::Errors,
        error_message::NOT_AT_THIS_TIME,
    ))
}

/// A bare `/wave`-style command: the word is a scraped emote name. `None` when
/// it isn't one (falls through to unknown-command). The reference refused
/// `/wave` during a waiting event page with message 67 and kept the page.
fn parse_canned_emote(cmd: &str, rest: &str, ctx: &SlashCtx) -> Option<SlashOutcome> {
    use ffxi_proto::map::emote;
    let id = ffxi_vocab::emote_names::id_for_command(cmd)?;
    if emote::HELM_ONLY.contains(&id) || id == emote::BELL || id == emote::JOB {
        // HELM ids are server-initiated; Bell/Job have their own commands.
        return None;
    }
    if ctx.facts.in_event {
        return Some(not_at_this_time());
    }
    Some(emote_outcome(ctx, id, rest, 0))
}

/// The same, reached through the install's alias group so a name LSB spells
/// differently still lands: `/nod` and `/yes` are both emote 7, but the enum
/// only calls it `Yes`.
fn canned_emote(surface: &CommandSurface, word: &str, ctx: &SlashCtx) -> Option<SlashOutcome> {
    // The scraped names match in any case; retail words do not (unverified).
    if word.bytes().any(|b| b.is_ascii_uppercase()) {
        return None;
    }
    std::iter::once(word)
        .chain(surface.alias_group(word))
        .find_map(|name| parse_canned_emote(name, ctx.rest, ctx))
}

pub use kuluu_render::snapshot::system_chat_line;

/// The player states a c2s 0x0E7 leaves in: standing, 7 and resting
/// (docs/charts/packet-request-bytes.md).
const LOGOUT_STATUSES: [u8; 3] = [0, 7, 0x21];

/// `/logout` and `/shutdown`. Any word but `on` or `off` counts as no word.
fn parse_reqlogout(c: &SlashCtx, shutdown: bool) -> SlashOutcome {
    let kind = match (c.rest.split_whitespace().next(), shutdown) {
        (Some("on"), false) => ReqLogoutKind::LogoutOn,
        (Some("off"), false) => ReqLogoutKind::LogoutOff,
        (_, false) => ReqLogoutKind::LogoutToggle,
        (Some("on"), true) => ReqLogoutKind::ShutdownOn,
        (Some("off"), true) => ReqLogoutKind::ShutdownOff,
        (_, true) => ReqLogoutKind::ShutdownToggle,
    };
    let arms = matches!(
        kind,
        ReqLogoutKind::LogoutToggle
            | ReqLogoutKind::LogoutOn
            | ReqLogoutKind::ShutdownToggle
            | ReqLogoutKind::ShutdownOn,
    );
    // The reference refused `/logout` while an event frame was up, and the
    // event stayed open. Its `/shutdown` refusal text was not captured; that
    // client kept running and its account stayed online. Whether either sent
    // a request packet was not observed.
    // The reference refused `/logout` with the same line in the fishing wait
    // and fight phases, and fishing ran on (docs/fishing-branches-paired-
    // observations-20261202.json C3, C4).
    if arms && (c.facts.in_event || c.facts.fishing) {
        return not_at_this_time();
    }
    // Typed while engaged, the reference prints nothing and sends nothing.
    if c.facts.attack_stance || !LOGOUT_STATUSES.contains(&c.facts.own_status) {
        return SILENT;
    }
    if arms {
        SlashOutcome::Commands(vec![
            AgentCommand::ReqLogout { kind },
            AgentCommand::Heal { mode: HealMode::On },
        ])
    } else {
        SlashOutcome::Command(AgentCommand::ReqLogout { kind })
    }
}

/// Split a retail command's arguments, honouring the double quotes that wrap a
/// name containing spaces.
/// Unverified: no tracked observation of retail's quoting.
pub(crate) fn split_command_args(rest: &str) -> Vec<String> {
    let mut args: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut open = false;
    let mut started = false;
    for ch in rest.chars() {
        match ch {
            ARG_QUOTE if open => {
                open = false;
                args.push(std::mem::take(&mut current));
                started = false;
            }
            ARG_QUOTE => {
                open = true;
                started = true;
            }
            _ if ch.is_whitespace() && !open => {
                if started {
                    args.push(std::mem::take(&mut current));
                    started = false;
                }
            }
            _ => {
                current.push(ch);
                started = true;
            }
        }
    }
    if started {
        args.push(current);
    }
    args
}

/// A spell/ability/weaponskill argument: retail takes the name, and Kuluu keeps
/// accepting the raw id the menus and the agent socket speak in.
/// That retail takes only the name is unverified.
fn action_id(word: &str, by_name: fn(&str) -> Option<u16>) -> Option<u32> {
    word.parse::<u32>()
        .ok()
        .or_else(|| by_name(word).map(u32::from))
}

/// The member in one of the eighteen `<pN>`/`<aNN>` slots, in the same order
/// as the chat text tokens.
fn party_slot_target(slot: usize, ctx: &SlashCtx) -> Option<(u32, u16)> {
    let occupants = crate::view_native::party_slots::slot_occupants(
        ctx.party,
        ctx.self_char_id,
        ctx.facts.party_order,
    );
    match (*occupants.get(slot)?)? {
        crate::view_native::party_slots::SlotOccupant::Member(member) => {
            Some((member.id, member.target_index(ctx.zone_id)))
        }
        crate::view_native::party_slots::SlotOccupant::SelfPlayer => {
            let id = ctx.self_char_id?;
            let index = ctx
                .entities
                .iter()
                .find(|e| e.id == id)
                .map(|e| e.act_index)
                .unwrap_or(0);
            Some((id, index))
        }
    }
}

fn resolve_target_token(token: &str, ctx: &SlashCtx) -> Result<(u32, u16), String> {
    let lower = token.to_ascii_lowercase();
    match lower.as_str() {
        SELF_TARGET_TOKEN => {
            let id = ctx
                .self_char_id
                .ok_or_else(|| format!("{token}: self not resolved yet"))?;
            let index = ctx
                .entities
                .iter()
                .find(|e| e.id == id)
                .map(|e| e.act_index)
                .unwrap_or(0);
            Ok((id, index))
        }
        CURRENT_TARGET_TOKEN => {
            resolve_action_target("", ctx.entities, ctx.self_pos, ctx.current_target)
                .ok_or_else(|| format!("{token}: no target"))
        }
        BATTLE_TARGET_TOKEN => {
            let id = ctx
                .battle_target
                .ok_or_else(|| format!("{token}: not engaged"))?;
            let index = ctx
                .entities
                .iter()
                .find(|e| e.id == id)
                .map(|e| e.act_index)
                .unwrap_or(0);
            Ok((id, index))
        }
        PET_TARGET_TOKEN => {
            let targid = ctx
                .self_pet_targid
                .ok_or_else(|| format!("{token}: no pet"))?;
            ctx.entities
                .iter()
                .find(|e| e.act_index == targid)
                .map(|e| (e.id, e.act_index))
                .ok_or_else(|| format!("{token}: pet not in view"))
        }
        "<lastst>" => {
            let id = ctx
                .facts
                .last_sub_target
                .ok_or_else(|| format!("{token}: no sub-target pick"))?;
            ctx.entities
                .iter()
                .find(|e| e.id == id)
                .map(|e| (e.id, e.act_index))
                .ok_or_else(|| format!("{token}: last sub-target not in view"))
        }
        "<ft>" | "<focust>" => {
            let id = ctx
                .facts
                .focus_target
                .ok_or_else(|| format!("{token}: no focus target"))?;
            ctx.entities
                .iter()
                .find(|e| e.id == id)
                .map(|e| (e.id, e.act_index))
                .ok_or_else(|| format!("{token}: focus target not in view"))
        }
        _ => match crate::view_native::party_slots::token_slot(&lower) {
            Some(slot) => {
                party_slot_target(slot, ctx).ok_or_else(|| format!("{token}: nobody in that slot"))
            }
            None if UNRESOLVED_TARGET_TOKENS.contains(&lower.as_str()) => {
                kuluu_session::unimplemented::note(&format!("target token {token}"));
                Err(format!("{token}: unresolved"))
            }
            None => Err(format!("unknown target token `{token}`")),
        },
    }
}

/// What an action command's target argument resolved to.
enum TargetArg {
    Resolved((u32, u16), usize),
    /// Retail's sub-target cursor takes it from here (unverified).
    Picker {
        narrow: Option<ffxi_vocab::valid_target::TargetFlags>,
        used: usize,
    },
}

/// Resolve the target argument of an action command. No argument, or a
/// sub-target token, hands the choice to retail's cursor; `<me>`, `<t>`,
/// `<bt>`, `<pet>`, party slots, a name, or a raw `id [index]` pair resolve
/// here and the action fires without the cursor.
/// Unverified: no tracked record of which forms retail sends to its cursor.
fn resolve_command_target(args: &[String], ctx: &SlashCtx) -> Result<TargetArg, String> {
    let Some(first) = args.first() else {
        return Ok(TargetArg::Picker {
            narrow: None,
            used: 0,
        });
    };
    if let Ok(id) = first.parse::<u32>() {
        return match args.get(1).map(|t| t.parse::<u16>()) {
            Some(Ok(index)) => Ok(TargetArg::Resolved((id, index), 2)),
            Some(Err(_)) | None => {
                let index = ctx
                    .entities
                    .iter()
                    .find(|e| e.id == id)
                    .map(|e| e.act_index)
                    .unwrap_or(0);
                Ok(TargetArg::Resolved((id, index), 1))
            }
        };
    }
    if first.starts_with(TARGET_TOKEN_OPEN) && first.ends_with(TARGET_TOKEN_CLOSE) {
        if let Some(narrow) = sub_target_token(first) {
            return Ok(TargetArg::Picker { narrow, used: 1 });
        }
        return resolve_target_token(first, ctx).map(|pair| TargetArg::Resolved(pair, 1));
    }
    resolve_action_target(first, ctx.entities, ctx.self_pos, ctx.current_target)
        .map(|pair| TargetArg::Resolved(pair, 1))
        .ok_or_else(|| format!("no one named `{first}` nearby"))
}

fn parse_ground_target(args: &[String]) -> Result<[f32; 3], String> {
    match args {
        [] => Ok([0.0, 0.0, 0.0]),
        [x, y, z] => {
            let xyz: Result<Vec<f32>, _> = [x, y, z].iter().map(|p| p.parse::<f32>()).collect();
            match xyz {
                Ok(v) if v.iter().all(|c| c.is_finite()) => Ok([v[0], v[1], v[2]]),
                Ok(_) => Err("ground-target coords must be finite numbers".to_string()),
                Err(_) => Err("bad ground-target coords (expected three floats)".to_string()),
            }
        }
        _ => Err("bad ground-target coords (expected three floats)".to_string()),
    }
}

/// `/ninjutsu` and `/song` cast only their own kind. The reference refused a
/// learned song typed under `/ninjutsu`, and a learned Ninjutsu spell under
/// `/song`, with the command error.
fn parse_cast_of_kind(ctx: &SlashCtx, kind: MagicType) -> SlashOutcome {
    let args = split_command_args(ctx.rest);
    let Some(spell_id) = args.first().and_then(|name| spell_id(ctx, name)) else {
        return command_error(ctx);
    };
    let of_kind = match ctx
        .surface
        .spells()
        .and_then(|v| v.by_id(u16::try_from(spell_id).ok()?))
    {
        Some(entry) => entry.kind == kind,
        None => match kind {
            MagicType::Ninjutsu => ffxi_vocab::magic::is_ninjutsu(spell_id),
            MagicType::Songs => ffxi_vocab::magic::is_song(spell_id),
            _ => false,
        },
    };
    if of_kind {
        cast_spell(ctx, command_error)
    } else {
        command_error(ctx)
    }
}

/// A spell typed by number or by name. The install's names come first: they
/// keep the punctuation the player types ("Utsusemi: Ichi"), which the
/// built-in names drop. With an install, the built-in forms ("Utsusemi Ichi")
/// no longer resolve, as in the reference.
fn spell_id(ctx: &SlashCtx, word: &str) -> Option<u32> {
    word.parse::<u32>()
        .ok()
        .or_else(|| {
            ctx.surface
                .spells()
                .and_then(|v| v.by_name(word))
                .map(|e| u32::from(e.id))
        })
        .or_else(|| {
            // An install that names its spells accepts only those names.
            ctx.surface
                .spells()
                .is_none()
                .then(|| action_id(word, ffxi_vocab::spell_names::id_for))
                .flatten()
        })
}

fn parse_cast(ctx: &SlashCtx) -> SlashOutcome {
    cast_spell(ctx, |ctx| {
        combat::refuse_action_line(ctx, &split_command_args(ctx.rest))
    })
}

/// Every form the reference could not use printed the command error: no
/// spell, an unknown spell, no target argument (self-only spells included),
/// and a target word that resolves to nobody. In the Mog House a known spell
/// with no target prints only the area refusal
/// (docs/equip-gate-scope-race-check-and-moghouse-spell-paired-observations-implement-0e8f-w90-20261225.json).
/// `refuse` answers a spell the player cannot use: an unknown name, one not learned or one
/// the job cannot cast. `/ninjutsu` and `/song` give the error at once; their order with a
/// sub-target word is unobserved.
fn cast_spell(ctx: &SlashCtx, refuse: fn(&SlashCtx) -> SlashOutcome) -> SlashOutcome {
    let args = split_command_args(ctx.rest);
    let Some(spell_id) = args.first().and_then(|name| spell_id(ctx, name)) else {
        return refuse(ctx);
    };
    // The reference refuses a spell the player has not learned as it refuses
    // an unknown name, and sends nothing.
    if ctx
        .facts
        .spells_known
        .is_some_and(|known| !u16::try_from(spell_id).is_ok_and(|id| known.contains(&id)))
    {
        return refuse(ctx);
    }
    // A learned spell the job cannot cast fails the same way.
    if ctx
        .facts
        .job_refuses_spell
        .is_some_and(|refuses| u16::try_from(spell_id).is_ok_and(refuses))
    {
        return refuse(ctx);
    }
    let ((target_id, target_index), used) = match resolve_command_target(&args[1..], ctx) {
        Ok(TargetArg::Resolved(pair, used)) => (pair, used),
        Ok(TargetArg::Picker { used: 0, .. }) if ctx.facts.in_mog_house => {
            return SlashOutcome::Feedback(CommandFeedback::game_message(
                MessageResource::Errors,
                error_message::CANNOT_USE_HERE,
            ));
        }
        Ok(TargetArg::Picker { used: 0, .. }) => return command_error(ctx),
        Ok(TargetArg::Picker { narrow, .. }) => {
            return SlashOutcome::OpenSubTarget {
                action: kuluu_render::input_mode::SubTargetAction::Spell(
                    u16::try_from(spell_id).unwrap_or(u16::MAX),
                ),
                narrow,
            };
        }
        Err(_) => return command_error(ctx),
    };
    let Ok(coords) = parse_ground_target(&args[1 + used..]) else {
        return command_error(ctx);
    };
    SlashOutcome::Command(AgentCommand::Action {
        target_id,
        target_index,
        kind: ActionKind::CastMagic {
            spell_id,
            pos_x: coords[0],
            pos_y: coords[1],
            pos_z: coords[2],
        },
    })
}

/// The slot words of `/equip` and their equipment slot numbers. The
/// reference accepted `l.ring`; the side each `l.` and `r.` word names was
/// not observed.
const EQUIP_SLOT_WORDS: &[(&str, u8)] = &[
    ("main", 0),
    ("sub", 1),
    ("range", 2),
    ("ammo", 3),
    ("head", 4),
    ("body", 5),
    ("hands", 6),
    ("legs", 7),
    ("feet", 8),
    ("neck", 9),
    ("waist", 10),
    ("ear1", 11),
    ("l.ear", 11),
    ("ear2", 12),
    ("r.ear", 12),
    ("ring1", 13),
    ("l.ring", 13),
    ("ring2", 14),
    ("r.ring", 14),
    ("back", 15),
];

/// Entries of the install's notice and error tables that `/equip` prints.
const NOTICE_EQUIPMENT_CHANGED: u16 = 67;
const NOTICE_EQUIPMENT_REMOVED: u16 = 68;
const ERROR_EQUIPMENT_UNCHANGED: u16 = error_message::EQUIPMENT_UNCHANGED;
/// The Dual Wield job trait id: ability text entry 1536 + 18 of the install.
const TRAIT_DUAL_WIELD: u16 = 18;

fn parse_agent(rest: &str) -> SlashOutcome {
    let trimmed = rest.trim().to_ascii_lowercase();
    match trimmed.as_str() {
        "pause" => SlashOutcome::AgentControl(AgentControlOp::Pause),
        "resume" | "unpause" => SlashOutcome::AgentControl(AgentControlOp::Resume),
        "status" | "" => SlashOutcome::AgentControl(AgentControlOp::Status),
        other => extension_text(format!(
            "/agent: unknown subcommand `{other}` (use pause|resume|status)"
        )),
    }
}

fn parse_zone_change(rest: &str) -> SlashOutcome {
    let trimmed = rest.trim();
    if trimmed.is_empty() {
        return extension_text("/zonechange: usage `/zonechange <line_id>`".into());
    }
    match trimmed.parse::<u32>() {
        Ok(line_id) => SlashOutcome::Command(AgentCommand::RequestZoneChange { line_id }),
        Err(_) => extension_text(format!("/zonechange: bad line_id `{trimmed}`")),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZoneLineOp {
    Status,
    Set(kuluu_render::ZoneLineDisplay),
    Toggle,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LightsOp {
    Status,

    Enable(Option<bool>),

    Shadowed(u32),

    Flicker(Option<bool>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubAreaOp {
    List,
    Load(u32),
    /// Whichever sub-area's trigger volume holds the player right now.
    Here,
}

/// `//subarea` is a developer command with no reference counterpart. Notes on
/// zone data often give sub-area ids in hex, so `//subarea 0x1CE` works as well
/// as `//subarea 462`.
fn parse_u32_auto_radix(s: &str) -> Option<u32> {
    match s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        Some(hex) => u32::from_str_radix(hex, 16).ok(),
        None => s.parse().ok(),
    }
}

fn parse_keybinds(rest: &str) -> SlashOutcome {
    let mut parts = rest.splitn(2, char::is_whitespace);
    let verb = parts.next().unwrap_or("").trim().to_ascii_lowercase();
    let arg = parts.next().unwrap_or("").trim();
    match verb.as_str() {
        "" => extension_text(
            "/keybinds: usage `/keybinds preset <compact1|compact2|standard> | list | reset`"
                .into(),
        ),
        "preset" => match Preset::from_slug(arg) {
            Some(preset) => SlashOutcome::ApplyKeybinds(KeybindUpdate::Preset(preset)),
            None => extension_text(format!(
                "/keybinds: unknown preset `{arg}` -- try compact1, compact2, or standard"
            )),
        },
        "list" => SlashOutcome::ApplyKeybinds(KeybindUpdate::List),
        "reset" => SlashOutcome::ApplyKeybinds(KeybindUpdate::Reset),
        other => extension_text(format!(
            "/keybinds: unknown verb `{other}` -- try preset, list, or reset"
        )),
    }
}

fn resolve_name<'a>(
    name: &str,
    entities: &'a [WireEntity],
    self_pos: WireVec3,
) -> Option<&'a WireEntity> {
    let needle = name.to_ascii_lowercase();
    let mut matches: Vec<&WireEntity> = entities
        .iter()
        .filter(|e| {
            e.name
                .as_deref()
                .map(|n| n.to_ascii_lowercase().starts_with(&needle))
                .unwrap_or(false)
        })
        .collect();
    if matches.is_empty() {
        return None;
    }
    matches.sort_by(|a, b| {
        let pc_rank = |e: &WireEntity| matches!(e.kind, kuluu_snapshot::EntityKind::Pc) as u8;

        pc_rank(b).cmp(&pc_rank(a)).then_with(|| {
            let da = sq_dist(a.pos, self_pos);
            let db = sq_dist(b.pos, self_pos);
            da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
        })
    });
    matches.into_iter().next()
}

/// What a check's target argument names.
enum CheckArg {
    Entity(u32, u16),
    /// A sub-target token with no pick yet, and its filter.
    Hold(Option<ffxi_vocab::valid_target::TargetFlags>),
}

fn resolve_action_target(
    name: &str,
    entities: &[WireEntity],
    self_pos: WireVec3,
    current_target: Option<u32>,
) -> Option<(u32, u16)> {
    if name.is_empty() {
        let id = current_target?;
        let ent = entities.iter().find(|e| e.id == id)?;
        Some((ent.id, ent.act_index))
    } else {
        resolve_name(name, entities, self_pos).map(|e| (e.id, e.act_index))
    }
}

fn sq_dist(a: WireVec3, b: WireVec3) -> f32 {
    let dx = a.x - b.x;
    let dy = a.y - b.y;
    let dz = a.z - b.z;
    dx * dx + dy * dy + dz * dz
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use kuluu_snapshot::{Entity as WireEntity, EntityKind, Vec3 as WireVec3};

    fn ent(id: u32, name: &str, kind: EntityKind, x: f32, y: f32) -> WireEntity {
        WireEntity {
            id,
            act_index: id as u16,
            kind,
            name: Some(name.into()),
            pos: WireVec3 { x, y, z: 0.0 },
            heading: 0,
            hp_pct: None,
            bt_target_id: 0,
            name_vis: None,
            face_target: 0,
            position_update: None,
            claim_id: 0,
            speed: 0,
            speed_base: 0,
            look: None,
            animation: 0,
            animationsub: 0,
            mount: None,
            status: 0,
            char_flags: Default::default(),
            monstrosity: false,
            monster_name: None,
            costume: None,
        }
    }

    fn empty_entities() -> Vec<WireEntity> {
        Vec::new()
    }

    #[test]
    fn debug_chat_command_controls_its_own_visibility() {
        for (command, expected) in [
            ("\u{002F}\u{002F}debugchat", None),
            ("\u{002F}\u{002F}debugchat toggle", None),
            ("\u{002F}\u{002F}debugchat on", Some(true)),
            ("\u{002F}\u{002F}debugchat off", Some(false)),
        ] {
            assert!(matches!(
                parse_slash_t(command, &empty_entities(), origin(), None, None),
                SlashOutcome::SetDebugChat(value) if value == expected
            ));
        }
        assert!(matches!(
            parse_slash_t(
                "\u{002F}\u{002F}debugchat invalid",
                &empty_entities(),
                origin(),
                None,
                None
            ),
            SlashOutcome::Feedback(CommandFeedback::ExtensionText(_))
        ));
    }

    fn is_silent(out: &SlashOutcome) -> bool {
        matches!(out, SlashOutcome::Feedback(CommandFeedback::Silent))
    }

    fn is_command_error(out: &SlashOutcome, line: &str) -> bool {
        matches!(
            out,
            SlashOutcome::Feedback(CommandFeedback::CommandError { echo }) if echo == line
        )
    }

    fn origin() -> WireVec3 {
        WireVec3 {
            x: 0.0,
            y: 0.0,
            z: 0.0,
        }
    }

    /// A table standing in for an install's, carrying only the alias groups
    /// the tests exercise. Built rather than read so the suite pins alias
    /// resolution on a machine with no game files.
    fn test_surface() -> CommandSurface {
        use ffxi_dat::main_dll::{ClientCommand, CommandTable};
        let rows: &[(&[&str], u16)] = &[
            (&["say", "s"], 0x0001),
            (&["shout", "sh"], 0x0002),
            (&["tell", "t"], 0x0004),
            (&["party", "p"], 0x0005),
            (&["partycmd", "pcmd"], 0x0056),
            (&["join"], 0x0058),
            (&["decline"], 0x0059),
            (&["linkshell", "l"], 0x0006),
            (&["linkshell2", "l2"], 0x0007),
            (&["unity", "u"], 0x0008),
            (&["emote", "em"], 0x000b),
            (&["attack", "a"], 0x001d),
            (&["attackoff"], 0x001e),
            (&["target", "ta"], 0x0017),
            (&["targetnpc"], 0x0019),
            (&["targetbnpc"], 0x001a),
            (&["assist", "as"], 0x0020),
            (&["item"], 0x0022),
            (&["equip"], 0x0024),
            (&["magic", "ma"], 0x0025),
            (&["weaponskill", "ws"], 0x0026),
            (&["jobability", "ja"], 0x002b),
            (&["shoot", "range", "ra", "throw"], 0x001c),
            (&["heal"], 0x0032),
            (&["sit"], 0x0033),
            (&["fish"], 0x0036),
            (&["dig"], 0x0037),
            (&["help", "h"], 0x0021),
            (&["sendpost"], 0x007d),
            (&["check", "c"], 0x0045),
            (&["checkname", "cn"], 0x0046),
            (&["checkparam"], 0x0047),
            (&["logout"], 0x0043),
            (&["shutdown"], 0x0044),
            (&["clock"], 0x003f),
            (&["map"], 0x004f),
            (&["bank"], 0x006c),
            (&["locker"], 0x006d),
            (&["storage"], 0x006e),
            (&["satchel"], 0x006f),
            (&["sack"], 0x0070),
            (&["case"], 0x0071),
            (&["wardrobe"], 0x0072),
            (&["wardrobe2"], 0x0073),
            (&["wardrobe8"], 0x0079),
            (&["recycle"], 0x007a),
            (&["bank2"], 0x007b),
            (&["mailbox", "deliverybox"], 0x007c),
            (&["follow"], 0x005b),
            (&["nod", "yes"], 0x00a9),
            (&["goodbye", "farewell"], 0x00ab),
            (&["disgusted", "upset"], 0x00bc),
            (&["wave"], 0x00aa),
            (&["kneel"], 0x00a5),
            (&["bell"], 0x00eb),
            (&["jobemote"], 0x00ec),
            (&["?"], 0x0103),
            (&["recast"], 0x002e),
            (&["ver"], 0x0210),
            (&["playtime", "playlog"], 0x0211),
            (&["chatmode", "cm"], 0x0212),
            (&["lastsynth"], 0x0213),
            (&["servmes", "smes"], 0x0214),
            (&["targetpc"], 0x0215),
            (&["friendlist", "flist"], 0x0216),
            (&["blacklist", "blist"], 0x0219),
            (&["mutelist", "mlist"], 0x0217),
            (&["recruitlist", "rlist"], 0x0218),
            // The numbers of the rows below only keep the groups apart.
            (&["ninjutsu", "nin"], 0x0201),
            (&["song", "so"], 0x0202),
            (&["pet"], 0x0203),
            (&["bstpet"], 0x0204),
            (&["monsterskill", "ms"], 0x0205),
            (&["mount"], 0x0206),
            (&["equipset"], 0x0207),
            (&["lockstyleset"], 0x0208),
            (&["lockstyle"], 0x0209),
            (&["returntrust", "retr"], 0x020a),
            (&["returnfaith", "refa"], 0x020b),
            (&["macro"], 0x020c),
            (&["itemsearch"], 0x020d),
            // A test id; the install's table supplies the real one.
            (&["search", "sea"], 0x0090),
        ];
        let entries = rows
            .iter()
            .flat_map(|(names, id)| {
                names.iter().map(move |name| ClientCommand {
                    name: (*name).to_owned(),
                    id: *id,
                    flags: 0,
                })
            })
            .collect();
        CommandSurface::new(CommandTable::from_entries(entries)).with_mount_names(
            ffxi_dat::MenuTextTable::from_entries(vec!["Chocobo".into(), "Raptor".into()]),
        )
    }

    #[test]
    fn region_map_aliases_share_a_direct_provider_intent() {
        use ffxi_dat::main_dll::{ClientCommand, CommandTable};
        use kuluu_render::hud::conquest_map::CONQUEST_PAGE;
        use kuluu_render::hud::menu_navigation::MenuRoute;
        use kuluu_render::hud::region_maps::RegionMap;
        let aliases = [
            ("regionmap", CONQUEST_PAGE),
            ("rmap", CONQUEST_PAGE),
            ("besiegemap", RegionMap::Besieged.page()),
            ("bmap", RegionMap::Besieged.page()),
            ("campaignmap", RegionMap::Campaign.page()),
            ("cmap", RegionMap::Campaign.page()),
            ("colonizationmap", RegionMap::Colonization.page()),
            ("colmap", RegionMap::Colonization.page()),
        ];
        // Each long and short pair shares one table id, as in the install.
        let surface = CommandSurface::new(CommandTable::from_entries(
            aliases
                .iter()
                .zip(0u16..)
                .map(|((name, _), index)| ClientCommand {
                    name: (*name).into(),
                    id: 42 + index / 2,
                    flags: 0,
                })
                .collect(),
        ));
        let mut registry = SlashCommandRegistry::default();
        registry
            .register("Region Info", REGION_INFO_COMMANDS)
            .unwrap();
        for (word, expected) in aliases {
            let outcome = parse_slash_with(
                &format!("/{word}"),
                &registry,
                &surface,
                &[],
                origin(),
                None,
                None,
                None,
                &[],
                kuluu_render::fishing_spot::FishingGate::Ready,
                None,
                None,
                SlashFacts::default(),
            );
            assert!(
                matches!(
                    outcome,
                    SlashOutcome::OpenProviderDirect {
                        route: MenuRoute::RegionInfo,
                        page,
                    } if page == expected
                ),
                "/{word}"
            );
        }
    }

    #[test]
    fn help_desk_alias_registration_emits_silent_direct_provider_intent() {
        use ffxi_dat::main_dll::{ClientCommand, CommandTable};
        use kuluu_render::hud::menu_navigation::{MenuPageId, MenuRoute};
        let surface = CommandSurface::new(CommandTable::from_entries(
            ["supportdesk", "sd", "helpdesk"]
                .into_iter()
                .map(|name| ClientCommand {
                    name: name.into(),
                    id: 42,
                    flags: 0,
                })
                .collect(),
        ));
        let mut registry = SlashCommandRegistry::default();
        registry.register("Help Desk", HELP_DESK_COMMANDS).unwrap();
        for word in ["supportdesk", "sd", "helpdesk"] {
            let parse = |registry: &SlashCommandRegistry| {
                parse_slash_with(
                    &format!("/{word}"),
                    registry,
                    &surface,
                    &[],
                    origin(),
                    None,
                    None,
                    None,
                    &[],
                    kuluu_render::fishing_spot::FishingGate::Ready,
                    None,
                    None,
                    SlashFacts::default(),
                )
            };
            assert!(matches!(
                parse(&registry),
                SlashOutcome::OpenProviderDirect {
                    route: MenuRoute::HelpDesk,
                    page: MenuPageId::ROOT
                }
            ));
            assert!(matches!(
                parse(&SlashCommandRegistry::default()),
                SlashOutcome::Feedback(CommandFeedback::Unimplemented { .. })
            ));
        }
    }

    fn parse_slash_t(
        buffer: &str,
        entities: &[WireEntity],
        self_pos: WireVec3,
        current_target: Option<u32>,
        zone_id: Option<u16>,
    ) -> SlashOutcome {
        parse_slash(
            buffer,
            &test_surface(),
            entities,
            self_pos,
            current_target,
            zone_id,
            None,
            &[],
            kuluu_render::fishing_spot::FishingGate::Ready,
            None,
            None,
        )
    }

    pub(crate) fn parse_with_registry(
        buffer: &str,
        registry: &SlashCommandRegistry,
    ) -> SlashOutcome {
        parse_slash_with(
            buffer,
            registry,
            &test_surface(),
            &empty_entities(),
            origin(),
            None,
            None,
            None,
            &[],
            kuluu_render::fishing_spot::FishingGate::Ready,
            None,
            None,
            SlashFacts::default(),
        )
    }

    /// /keyitem opens Key Items through KeyItemsMenuPlugin's registration;
    /// without it the word is unclaimed.
    #[test]
    fn key_items_own_the_keyitem_command() {
        let without = SlashCommandRegistry::default();
        assert!(!matches!(
            parse_with_registry("/keyitem", &without),
            SlashOutcome::OpenKeyItems
        ));
        let mut app = App::new();
        register_key_item_commands(&mut app);
        register_key_item_commands(&mut app);
        let registry = app.world().resource::<SlashCommandRegistry>();
        assert!(matches!(
            parse_with_registry("/keyitem", registry),
            SlashOutcome::OpenKeyItems
        ));
        assert_eq!(owners_of(registry, "keyitem"), ["Key Items"]);
    }

    /// Each group registered for `word`, with its title.
    fn owners_of<'a>(registry: &'a SlashCommandRegistry, word: &str) -> Vec<&'a str> {
        registry
            .groups
            .iter()
            .filter(|(_, group)| group.iter().any(|command| command.names.contains(&word)))
            .map(|(title, _)| *title)
            .collect()
    }

    /// /quest belongs to QuestsMenuPlugin's registration and opens the
    /// window root; without it the word is unclaimed.
    #[test]
    fn quests_menu_owns_the_quest_command() {
        use kuluu_render::hud::menu_navigation::{MenuPageId, MenuRoute};
        let opens_quests = |registry: &SlashCommandRegistry| {
            matches!(
                parse_with_registry("/quest", registry),
                SlashOutcome::OpenProviderDirect {
                    route: MenuRoute::Quests,
                    page: MenuPageId::ROOT,
                }
            )
        };
        assert!(!opens_quests(&SlashCommandRegistry::default()));
        let mut app = App::new();
        register_quest_commands(&mut app);
        register_quest_commands(&mut app);
        let registry = app.world().resource::<SlashCommandRegistry>();
        assert!(opens_quests(registry));
        assert_eq!(owners_of(registry, "quest"), ["Quests"]);
    }

    /// /mission belongs to MissionJournalPlugin's registration and opens the
    /// player's nation page; without it the word is unclaimed.
    #[test]
    fn mission_journal_owns_the_mission_command() {
        let opens_missions = |registry: &SlashCommandRegistry| {
            matches!(
                parse_with_registry("/mission", registry),
                SlashOutcome::OpenOwnNationMissions
            )
        };
        assert!(!opens_missions(&SlashCommandRegistry::default()));
        let mut app = App::new();
        register_mission_commands(&mut app);
        register_mission_commands(&mut app);
        let registry = app.world().resource::<SlashCommandRegistry>();
        assert!(opens_missions(registry));
        assert_eq!(owners_of(registry, "mission"), ["Missions"]);
    }

    /// The window owners each claim their words once, and a composition
    /// without them claims none. The root menu lists the four windows either
    /// way: its rows do not read the command registry.
    #[test]
    fn omitting_slash_window_commands_leaves_root_menu_rows() {
        use crate::view_native::conquest::RegionInfoMenuPlugin;
        use crate::view_native::text_input::mission_journal::MissionJournalPlugin;
        use crate::view_native::text_input::quests_menu::QuestsMenuPlugin;
        use crate::view_native::text_input::KeyItemsMenuPlugin;
        use kuluu_render::hud::menu::{entries_for, DynamicMenu};
        use kuluu_render::input_mode::MenuKind;
        const WORDS: [&str; 11] = [
            "keyitem",
            "quest",
            "mission",
            "regionmap",
            "rmap",
            "besiegemap",
            "bmap",
            "campaignmap",
            "cmap",
            "colonizationmap",
            "colmap",
        ];
        let root_rows = || entries_for(MenuKind::Root, false, &DynamicMenu::default());
        let listed = |rows: &[&str]| {
            ["Region Info", "Missions", "Quests", "Key Items"]
                .iter()
                .all(|label| rows.contains(label))
        };

        let omitted = SlashCommandRegistry::default();
        for word in WORDS {
            assert!(owners_of(&omitted, word).is_empty(), "/{word}");
        }
        assert!(listed(&root_rows()));

        let mut app = App::new();
        app.add_plugins((
            KeyItemsMenuPlugin,
            QuestsMenuPlugin,
            MissionJournalPlugin,
            RegionInfoMenuPlugin,
        ));
        let registry = app.world().resource::<SlashCommandRegistry>();
        for word in WORDS {
            assert_eq!(owners_of(registry, word).len(), 1, "/{word}");
        }
        assert!(listed(&root_rows()));
    }

    /// Without the Key Items window, the slash window commands keep their
    /// owners.
    #[test]
    fn omitting_the_key_item_window_leaves_slash_window_owners() {
        use crate::view_native::conquest::RegionInfoMenuPlugin;
        use crate::view_native::text_input::mission_journal::MissionJournalPlugin;
        use crate::view_native::text_input::quests_menu::QuestsMenuPlugin;
        use crate::view_native::text_input::KeyItemsMenuPlugin;
        use bevy::prelude::{MinimalPlugins, PluginGroup, Startup};
        use kuluu_render::hud::key_item_window::KeyItemWindowPlugin;
        use kuluu_render::hud::menu_navigation::{MenuPageId, MenuRoute};
        use kuluu_render::hud::presentation::HudPresentationPlugins;

        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            bevy::asset::AssetPlugin::default(),
            bevy::image::ImagePlugin::default(),
        ));
        app.add_plugins(kuluu_render::HudPlugin);
        app.add_plugins(
            HudPresentationPlugins::new(Startup)
                .build()
                .disable::<KeyItemWindowPlugin>(),
        );
        app.add_plugins((
            KeyItemsMenuPlugin,
            QuestsMenuPlugin,
            MissionJournalPlugin,
            RegionInfoMenuPlugin,
        ));
        assert!(!app.is_plugin_added::<KeyItemWindowPlugin>());

        let registry = app.world().resource::<SlashCommandRegistry>();
        assert!(matches!(
            parse_with_registry("/quest", registry),
            SlashOutcome::OpenProviderDirect {
                route: MenuRoute::Quests,
                page: MenuPageId::ROOT,
            }
        ));
        assert!(matches!(
            parse_with_registry("/mission", registry),
            SlashOutcome::OpenOwnNationMissions
        ));
        for line in [
            "/regionmap",
            "/besiegemap",
            "/campaignmap",
            "/colonizationmap",
        ] {
            assert!(
                matches!(
                    parse_with_registry(line, registry),
                    SlashOutcome::OpenProviderDirect {
                        route: MenuRoute::RegionInfo,
                        ..
                    }
                ),
                "{line}"
            );
        }
        assert!(matches!(
            parse_with_registry("/keyitem", registry),
            SlashOutcome::OpenKeyItems
        ));
    }

    /// Omitting FishingInputPlugin leaves /fish unclaimed; registering the
    /// group twice keeps one owner.
    #[test]
    fn fishing_input_owns_the_fish_command() {
        let without = SlashCommandRegistry::default();
        assert!(!matches!(
            parse_with_registry("/fish", &without),
            SlashOutcome::FishingAttempt(_)
        ));
        let mut app = App::new();
        register_fishing_commands(&mut app);
        register_fishing_commands(&mut app);
        let registry = app.world().resource::<SlashCommandRegistry>();
        assert!(matches!(
            parse_with_registry("/fish", registry),
            SlashOutcome::FishingAttempt(kuluu_render::fishing_spot::FishingGate::Ready)
        ));
        assert_eq!(registry.groups.len(), 1);
    }

    /// Omitting PartyInteractionPlugin leaves party words unclaimed while chat
    /// and other commands still dispatch (kuluu-next-5te.2).
    #[test]
    fn party_input_is_owned_by_its_plugin() {
        let mut without = SlashCommandRegistry::default();
        without.register("Chat", CHAT_COMMANDS).unwrap();
        for line in ["/pcmd add Readability", "/join", "/decline"] {
            assert!(
                !matches!(
                    parse_with_registry(line, &without),
                    SlashOutcome::Command(_)
                ),
                "{line} must not submit without the party plugin"
            );
        }
        assert!(matches!(
            parse_with_registry("/s hello", &without),
            SlashOutcome::Command(AgentCommand::Chat { .. })
        ));

        let mut app = App::new();
        app.add_plugins(PartyInteractionPlugin);
        let registry = app.world().resource::<SlashCommandRegistry>();
        assert!(matches!(
            parse_with_registry("/join", registry),
            SlashOutcome::Command(AgentCommand::PartyRespond { accept: true })
        ));
        assert!(render_help_with(&test_surface(), registry, Surface::Retail).contains("[Party]"));
    }

    fn flag(flag: ConfigFlag, change: FlagChange) -> AgentCommand {
        AgentCommand::SetConfigFlag { flag, change }
    }

    /// The forms of docs/social-status-observations.json. `None` is a form
    /// that sent nothing and printed nothing.
    #[test]
    fn social_status_forms_send_what_the_reference_sent() {
        use ConfigFlag::{Anonymous, HideHeadgear, Mentor};
        use FlagChange::{Lower, Raise, Toggle};
        let mut app = App::new();
        app.add_plugins(SocialStatusPlugin);
        let registry = app.world().resource::<SlashCommandRegistry>();
        let rows: [(&str, Option<AgentCommand>); 13] = [
            ("/anonymous", Some(flag(Anonymous, Toggle))),
            ("/anonymous on", Some(flag(Anonymous, Raise))),
            ("/anonymous off", Some(flag(Anonymous, Lower))),
            ("/anonymous zzz", None),
            ("/displayhead", Some(flag(HideHeadgear, Toggle))),
            ("/displayhead on", Some(flag(HideHeadgear, Lower))),
            ("/displayhead off", Some(flag(HideHeadgear, Raise))),
            ("/displayhead zzz", None),
            ("/mentor", Some(flag(Mentor, Toggle))),
            ("/mentor on", Some(flag(Mentor, Raise))),
            ("/mentor off", Some(flag(Mentor, Lower))),
            ("/mentor zzz", None),
            ("/seacom 4 ddd", None),
        ];
        for (line, want) in rows {
            let got = parse_with_registry(line, registry);
            match want {
                Some(want) => assert!(
                    matches!(&got, SlashOutcome::Command(command) if format!("{command:?}") == format!("{want:?}")),
                    "{line}"
                ),
                None => assert!(
                    matches!(got, SlashOutcome::Feedback(CommandFeedback::Silent)),
                    "{line}"
                ),
            }
        }
    }

    #[test]
    fn friend_list_status_forms_send_the_away_flag_and_print_their_line() {
        let mut app = App::new();
        app.add_plugins(SocialStatusPlugin);
        let registry = app.world().resource::<SlashCommandRegistry>();
        for (line, change, entry) in [
            ("/away", FlagChange::Raise, system_message::FRIEND_LIST_AWAY),
            (
                "/away zzz",
                FlagChange::Raise,
                system_message::FRIEND_LIST_AWAY,
            ),
            (
                "/online",
                FlagChange::Lower,
                system_message::FRIEND_LIST_ONLINE,
            ),
            (
                "/hide",
                FlagChange::Lower,
                system_message::FRIEND_LIST_INVISIBLE,
            ),
        ] {
            let SlashOutcome::CommandWithFeedback { command, feedback } =
                parse_with_registry(line, registry)
            else {
                panic!("{line}");
            };
            assert!(
                matches!(
                    command,
                    AgentCommand::SetConfigFlag { flag: ConfigFlag::Away, change: got } if got == change
                ),
                "{line}"
            );
            assert_eq!(
                feedback,
                CommandFeedback::game_message(MessageResource::System, entry),
                "{line}"
            );
        }
    }

    #[test]
    fn search_comment_forms_follow_the_reference() {
        let mut app = App::new();
        app.add_plugins(SocialStatusPlugin);
        let registry = app.world().resource::<SlashCommandRegistry>();
        for (line, want_line, want_text) in [
            ("/seacom 1 aaa", 0, "aaa"),
            ("/seacom 3 two words", 2, "two words"),
            ("/seacom 2", 1, ""),
        ] {
            assert!(
                matches!(
                    parse_with_registry(line, registry),
                    SlashOutcome::Command(AgentCommand::SetSearchCommentLine { line: got, text })
                        if got == want_line && text == want_text
                ),
                "{line}"
            );
        }
        for line in [
            "/seacom",
            "/seacom hello there",
            "/seacom 0 zzz",
            "/seacomup zzz",
            "/seacomup item 0",
            "/seacomup item 4",
            "/seacomup others 4",
            "/seacomup item sell",
            "/seacomup 1",
        ] {
            assert!(
                matches!(
                    parse_with_registry(line, registry),
                    SlashOutcome::Feedback(CommandFeedback::CommandError { echo }) if echo == line
                ),
                "{line}"
            );
        }
        for (line, kind) in [
            ("/seacomup", 0x73),
            ("/seacomup expparty", 0x13),
            ("/seacomup BattleContent 1", 0x21),
            ("/seacomup mission&quest 2", 0x32),
            ("/seacomup item 3", 0x43),
            ("/seacomup item 1x", 0x41),
            ("/seacomup linkshell 1 more", 0x51),
            ("/seacomup lookingforfriends", 0x61),
            ("/seacomup others 1", 0x73),
        ] {
            match parse_with_registry(line, registry) {
                SlashOutcome::CommandWithFeedback {
                    command: AgentCommand::RegisterSearchComment { genre, subtype },
                    feedback:
                        CommandFeedback::GameMessage {
                            resource: MessageResource::Notices,
                            index: SEARCH_COMMENT_REGISTERED,
                            ..
                        },
                } => assert_eq!(genre.comment_type(subtype), kind, "{line}"),
                other => panic!("{line}: {other:?}"),
            }
        }
    }

    /// Omitting SocialStatusPlugin leaves its words unclaimed.
    #[test]
    fn social_status_input_is_owned_by_its_plugin() {
        let without = SlashCommandRegistry::default();
        for line in ["/anonymous", "/away", "/seacomup"] {
            assert!(
                !matches!(
                    parse_with_registry(line, &without),
                    SlashOutcome::Command(_) | SlashOutcome::CommandWithFeedback { .. }
                ),
                "{line} must not submit without the social status plugin"
            );
        }
    }

    /// Each storage word names its container and carries the typed line.
    /// The reference opened the first Mog Wardrobe for `/wardrobe 2`.
    #[test]
    fn storage_words_name_their_containers_and_ignore_arguments() {
        use ffxi_proto::map::container::*;
        for (line, expected) in [
            ("/bank", LOC_MOGSAFE),
            ("/bank zzz", LOC_MOGSAFE),
            ("/bank2", LOC_MOGSAFE2),
            ("/storage", LOC_STORAGE),
            ("/locker", LOC_MOGLOCKER),
            ("/satchel", LOC_MOGSATCHEL),
            ("/sack", LOC_MOGSACK),
            ("/case", LOC_MOGCASE),
            ("/wardrobe", LOC_WARDROBE),
            ("/wardrobe 2", LOC_WARDROBE),
            ("/wardrobe2", LOC_WARDROBE2),
            ("/wardrobe8", LOC_WARDROBE8),
            ("/recycle", LOC_RECYCLEBIN),
        ] {
            match parse_slash_t(line, &empty_entities(), origin(), None, None) {
                SlashOutcome::OpenStorage(request) => {
                    assert_eq!(request.container, expected, "{line}");
                    assert_eq!(request.line, line);
                }
                other => panic!("{line}: {other:?}"),
            }
        }
        // The reference opened nothing for the upper-case word.
        let upper = parse_slash_t("/BANK", &empty_entities(), origin(), None, None);
        assert!(is_silent(&upper), "{upper:?}");
    }

    /// A level 99 White Mage who holds a Hume Tunic, a pair of Hume M Gloves
    /// (worn), an Onion Sword and an Antidote: the fixture of
    /// docs/equip-command-observations.json.
    fn parse_equipping(line: &str) -> SlashOutcome {
        parse_equipping_as(line, 3, 99)
    }

    fn held(index: u8, item_no: u16) -> kuluu_snapshot::InventoryItem {
        kuluu_snapshot::InventoryItem {
            container: 0,
            index,
            item_no,
            quantity: 1,
            locked: false,
            unselectable: false,
            lock_flg: 0,
            charges_remaining: None,
            next_use_vana_ts: None,
            use_delay_end_vana_ts: None,
            ready: None,
            bazaar_price: 0,
        }
    }

    fn parse_equipping_as(line: &str, main_job: u8, main_level: u8) -> SlashOutcome {
        let inventory = [
            held(3, 12631),
            held(4, 12754),
            held(5, 16534),
            held(6, 4148),
            held(7, 17391),
        ];
        let mut equipped = [None; 16];
        equipped[6] = Some(kuluu_snapshot::EquippedRef {
            container: 0,
            container_index: 4,
        });
        let item_names = |item_no: u16| {
            let names: &[&str] = match item_no {
                12631 => &["Hume Tunic"],
                12754 => &["Hume M Gloves"],
                16534 => &["Onion Sword"],
                4148 => &["Antidote"],
                17391 => &["Willow Fish. Rod", "willow fishing rod"],
                _ => &[],
            };
            names.iter().map(|name| (*name).to_owned()).collect()
        };
        let gear = GearFacts {
            inventory: &inventory,
            equipped: &equipped,
            main_job,
            main_level,
            traits: None,
            item_names: &item_names,
            item_races: &|item_no| Some(if item_no == 12631 { 0x0006 } else { 0x01FE }),
        };
        parse_equipping_with(line, gear)
    }

    fn parse_equipping_with(line: &str, gear: GearFacts) -> SlashOutcome {
        parse_equipping_for(line, gear, None)
    }

    fn parse_equipping_for(line: &str, gear: GearFacts, race: Option<u8>) -> SlashOutcome {
        let mut me = ent(1, "Self", EntityKind::Pc, 0.0, 0.0);
        me.look = race.map(|race| kuluu_snapshot::EntityLook::Equipped {
            face: 0,
            race,
            head: 0,
            body: 0,
            hands: 0,
            legs: 0,
            feet: 0,
            main: 0,
            sub: 0,
            ranged: 0,
        });
        let entities = vec![me];
        parse_slash_with(
            line,
            &all_plugin_commands(),
            &test_surface(),
            &entities,
            origin(),
            None,
            None,
            Some(1),
            &[],
            kuluu_render::fishing_spot::FishingGate::Ready,
            None,
            None,
            SlashFacts {
                gear: Some(gear),
                ..Default::default()
            },
        )
    }

    /// Two Bronze Knives held, the first worn in Main, as in m01-m04 of
    /// docs/solo-combat-paired-observations-20261128.json.
    fn parse_with_two_knives(line: &str, main_job: u8, traits: Option<&[u16]>) -> SlashOutcome {
        let inventory = [held(3, 16465), held(4, 16465)];
        let mut equipped = [None; 16];
        equipped[0] = Some(kuluu_snapshot::EquippedRef {
            container: 0,
            container_index: 3,
        });
        parse_equipping_with(
            line,
            GearFacts {
                inventory: &inventory,
                equipped: &equipped,
                main_job,
                main_level: 99,
                traits,
                item_names: &|_| vec!["Bronze Knife".to_owned()],
                item_races: &|_| None,
            },
        )
    }

    /// The reference refused a Hume Tunic on a Mithra and sent nothing
    /// (docs/command-sweep-magic-trust-equipment-paired-observations-implement-0e8f-w78-20261225.json).
    #[test]
    fn equip_refuses_an_item_the_race_cannot_wear() {
        const HUME_FEMALE: u8 = 2;
        const MITHRA: u8 = 7;
        let inventory = [held(3, 12631)];
        let gear = GearFacts {
            inventory: &inventory,
            equipped: &[],
            main_job: 3,
            main_level: 99,
            traits: None,
            item_names: &|_| vec!["Hume Tunic".to_owned()],
            item_races: &|_| Some(0x0006),
        };
        let line = "/equip body \"Hume Tunic\"";
        match parse_equipping_for(line, gear, Some(MITHRA)) {
            SlashOutcome::Feedback(CommandFeedback::GameMessage {
                resource: MessageResource::Errors,
                index: ERROR_EQUIPMENT_UNCHANGED,
                ..
            }) => {}
            other => panic!("expected the refusal, got {other:?}"),
        }
        for race in [Some(HUME_FEMALE), None] {
            assert!(matches!(
                parse_equipping_for(line, gear, race),
                SlashOutcome::CommandWithFeedback {
                    command: AgentCommand::Equip { equip_slot: 5, .. },
                    ..
                }
            ));
        }
    }

    /// With Dual Wield, the worn main weapon still decides
    /// (docs/charts/chat-client-side-lines.md).
    #[test]
    fn equip_refuses_a_sub_weapon_the_main_weapon_leaves_no_hand_for() {
        const BRONZE_KNIFE: u16 = 16465;
        const CLAYMORE: u16 = 16583;
        let inventory = [held(3, CLAYMORE), held(4, BRONZE_KNIFE), held(5, 16465)];
        let run = |main_index: Option<u8>| {
            let mut equipped = [None; 16];
            equipped[0] = main_index.map(|container_index| kuluu_snapshot::EquippedRef {
                container: 0,
                container_index,
            });
            parse_equipping_with(
                "/equip sub \"Bronze Knife\"",
                GearFacts {
                    inventory: &inventory,
                    equipped: &equipped,
                    main_job: 13,
                    main_level: 99,
                    traits: Some(&[TRAIT_DUAL_WIELD]),
                    item_names: &|item| {
                        vec![if item == CLAYMORE {
                            "Claymore".to_owned()
                        } else {
                            "Bronze Knife".to_owned()
                        }]
                    },
                    item_races: &|_| None,
                },
            )
        };
        for (main, entry) in [
            (None, error_message::SUB_WEAPON_NEEDS_MAIN),
            (Some(3), error_message::SUB_WEAPON_NEEDS_ONE_HANDED_MAIN),
        ] {
            match run(main) {
                SlashOutcome::Feedback(CommandFeedback::GameMessages {
                    resource: MessageResource::Errors,
                    indices,
                }) => assert_eq!(indices, vec![entry, ERROR_EQUIPMENT_UNCHANGED]),
                other => panic!("{main:?}: {other:?}"),
            }
        }
        assert!(matches!(
            run(Some(4)),
            SlashOutcome::CommandWithFeedback {
                command: AgentCommand::Equip { equip_slot: 1, .. },
                ..
            }
        ));
    }

    #[test]
    fn equip_sub_takes_the_copy_not_worn_in_main() {
        // NIN 99 has Dual Wield.
        for traits in [Some(&[18u16][..]), None] {
            match parse_with_two_knives("/equip sub \"Bronze Knife\"", 13, traits) {
                SlashOutcome::CommandWithFeedback {
                    command:
                        AgentCommand::Equip {
                            container: 0,
                            container_index: 4,
                            equip_slot: 1,
                        },
                    ..
                } => {}
                other => panic!("{traits:?}: {other:?}"),
            }
        }
    }

    #[test]
    fn equip_sub_weapon_without_dual_wield_prints_both_refusal_lines() {
        // WAR 99 has no Dual Wield trait.
        match parse_with_two_knives("/equip sub \"Bronze Knife\"", 1, Some(&[])) {
            SlashOutcome::Feedback(CommandFeedback::GameMessages {
                resource: MessageResource::Errors,
                indices,
            }) => assert_eq!(indices, [139, 142]),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn equip_sends_the_change_and_prints_the_notice() {
        for line in ["/equip body \"Hume Tunic\"", "/equip Body \"hume tunic\""] {
            match parse_equipping(line) {
                SlashOutcome::CommandWithFeedback {
                    command:
                        AgentCommand::Equip {
                            container: 0,
                            container_index: 3,
                            equip_slot: 5,
                        },
                    feedback:
                        CommandFeedback::GameMessage {
                            resource: MessageResource::Notices,
                            index: 67,
                            ..
                        },
                } => {}
                other => panic!("{line}: {other:?}"),
            }
        }
    }

    #[test]
    fn equip_matches_the_list_name_or_the_log_name() {
        for line in [
            "/equip range \"Willow Fishing Rod\"",
            "/equip range \"Willow Fish. Rod\"",
        ] {
            match parse_equipping(line) {
                SlashOutcome::CommandWithFeedback {
                    command:
                        AgentCommand::Equip {
                            container: 0,
                            container_index: 7,
                            equip_slot: 2,
                        },
                    ..
                } => {}
                other => panic!("{line}: {other:?}"),
            }
        }
    }

    #[test]
    fn equip_with_a_slot_word_alone_takes_the_worn_item_off() {
        match parse_equipping("/equip hands") {
            SlashOutcome::CommandWithFeedback {
                command:
                    AgentCommand::Equip {
                        container: 0,
                        container_index: 0,
                        equip_slot: 6,
                    },
                feedback:
                    CommandFeedback::GameMessage {
                        resource: MessageResource::Notices,
                        index: 68,
                        ..
                    },
            } => {}
            other => panic!("{other:?}"),
        }
        let empty = parse_equipping("/equip head");
        assert!(is_silent(&empty), "{empty:?}");
    }

    #[test]
    fn equip_refuses_an_item_the_job_or_no_slot_takes() {
        for line in ["/equip main \"Onion Sword\"", "/equip ammo \"Antidote\""] {
            match parse_equipping(line) {
                SlashOutcome::Feedback(CommandFeedback::GameMessage {
                    resource: MessageResource::Errors,
                    index: 142,
                    ..
                }) => {}
                other => panic!("{line}: {other:?}"),
            }
        }
    }

    #[test]
    fn equip_prints_nothing_for_an_item_not_held_already_worn_or_of_another_slot() {
        for line in [
            "/equip main \"Bogus Item\"",
            "/equip hands \"Hume M Gloves\"",
            "/equip ring1 \"Hume Tunic\"",
            "/equip l.ring \"Hume Tunic\"",
            "/equip head \"Hume Tunic\"",
        ] {
            let got = parse_equipping(line);
            assert!(is_silent(&got), "{line}: {got:?}");
        }
    }

    #[test]
    fn equip_before_the_job_is_known_leaves_the_judgement_to_the_server() {
        let worn = parse_equipping_as("/equip hands \"Hume M Gloves\"", 0, 0);
        assert!(is_silent(&worn), "{worn:?}");
        match parse_equipping_as("/equip main \"Onion Sword\"", 0, 0) {
            SlashOutcome::CommandWithFeedback {
                command: AgentCommand::Equip { equip_slot: 0, .. },
                ..
            } => {}
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn equip_with_an_unknown_slot_or_a_third_word_is_a_command_error() {
        for line in ["/equip foo \"Hume Tunic\"", "/equip legs Hume Slacks"] {
            let got = parse_equipping(line);
            assert!(is_command_error(&got, line), "{line}: {got:?}");
        }
        let got = parse_equipping("/equip body \"Hume Tunic\" <me>");
        assert!(
            is_command_error(&got, "/equip body \"Hume Tunic\" Self"),
            "the echo names the character: {got:?}"
        );
    }

    /// Install spell names as the November install writes them.
    fn test_spells() -> crate::view_native::command_surface::SpellVocabulary {
        use crate::view_native::command_surface::{SpellEntry, SpellVocabulary};
        let entry = |id, kind, name: &str| SpellEntry {
            id,
            kind,
            name: name.into(),
        };
        SpellVocabulary::new(vec![
            entry(1, MagicType::WhiteMagic, "Cure"),
            entry(338, MagicType::Ninjutsu, "Utsusemi: Ichi"),
            entry(394, MagicType::Songs, "Valor Minuet"),
        ])
    }

    fn parse_knowing(line: &str, spells_known: Option<&[u16]>) -> SlashOutcome {
        parse_casting(line, spells_known, None)
    }

    fn parse_casting(
        line: &str,
        spells_known: Option<&[u16]>,
        job_refuses_spell: Option<&dyn Fn(u16) -> bool>,
    ) -> SlashOutcome {
        let entities = vec![ent(1, "Self", EntityKind::Pc, 0.0, 0.0)];
        parse_slash_with(
            line,
            &all_plugin_commands(),
            &test_surface().with_spells(test_spells()),
            &entities,
            origin(),
            None,
            None,
            Some(1),
            &[],
            kuluu_render::fishing_spot::FishingGate::Ready,
            None,
            None,
            SlashFacts {
                spells_known,
                job_refuses_spell,
                ..Default::default()
            },
        )
    }

    /// A learned spell the job cannot cast fails under all three words and
    /// sends nothing; a spell the job can cast still casts.
    #[test]
    fn a_spell_the_job_cannot_cast_is_a_command_error() {
        for (word, spell, id) in [
            ("magic", "Cure", 1),
            ("ninjutsu", "Utsusemi: Ichi", 338),
            ("song", "Valor Minuet", 394),
        ] {
            let line = format!("/{word} \"{spell}\" <me>");
            let known = [id];
            let refused = parse_casting(&line, Some(&known), Some(&|spell| spell == id));
            assert!(is_command_error(&refused, &line), "{line}: {refused:?}");
            let cast = parse_casting(&line, Some(&known), Some(&|_| false));
            assert!(
                matches!(
                    cast,
                    SlashOutcome::Command(AgentCommand::Action {
                        kind: ActionKind::CastMagic { .. },
                        ..
                    })
                ),
                "{line}: {cast:?}"
            );
        }
    }

    /// The reference printed the command error for a spell the player had
    /// not learned, under each of the three words, and sent nothing.
    #[test]
    fn a_spell_that_is_not_learned_is_a_command_error() {
        for (word, spell, id) in [
            ("magic", "Cure", 1),
            ("ninjutsu", "Utsusemi: Ichi", 338),
            ("song", "Valor Minuet", 394),
        ] {
            let line = format!("/{word} \"{spell}\" <me>");
            let refused = parse_knowing(&line, Some(&[]));
            assert!(is_command_error(&refused, &line), "{line}: {refused:?}");
            for known in [Some(&[id][..]), None] {
                let cast = parse_knowing(&line, known);
                assert!(
                    matches!(
                        cast,
                        SlashOutcome::Command(AgentCommand::Action {
                            target_id: 1,
                            kind: ActionKind::CastMagic { spell_id, .. },
                            ..
                        }) if spell_id == u32::from(id)
                    ),
                    "{line} with {known:?}: {cast:?}"
                );
            }
            let unknown = format!("/{word} Zzzqq");
            assert!(is_command_error(&parse_knowing(&unknown, None), &unknown));
        }
    }

    /// Without the install's spell tables the built-in names and kinds
    /// still answer.
    #[test]
    fn ninjutsu_falls_back_to_built_in_spell_names() {
        let entities = vec![ent(1, "Self", EntityKind::Pc, 0.0, 0.0)];
        let run = |line: &str| {
            parse_slash_with(
                line,
                &all_plugin_commands(),
                &test_surface(),
                &entities,
                origin(),
                None,
                None,
                Some(1),
                &[],
                kuluu_render::fishing_spot::FishingGate::Ready,
                None,
                None,
                SlashFacts::default(),
            )
        };
        let cast = run("/ninjutsu \"Utsusemi Ichi\" <me>");
        assert!(
            matches!(
                cast,
                SlashOutcome::Command(AgentCommand::Action {
                    kind: ActionKind::CastMagic { spell_id: 338, .. },
                    ..
                })
            ),
            "{cast:?}"
        );
        let refused = run("/song \"Utsusemi Ichi\" <me>");
        assert!(is_command_error(&refused, "/song \"Utsusemi Ichi\" <me>"));
    }

    /// With the install's names loaded, the typed forms are the install's own
    /// ("Utsusemi: Ichi", "Corsair's Roll") and the built-in symbol forms stop
    /// resolving, as in the reference.
    #[test]
    fn typed_names_follow_the_install_tables() {
        use crate::view_native::command_surface::PetCommandEntry;
        let surface =
            test_surface()
                .with_spells(test_spells())
                .with_pet_commands(PetCommandVocabulary::new(vec![PetCommandEntry {
                    ordinal: 512 + 114,
                    kind: 1,
                    name: "Corsair's Roll".into(),
                }]));
        let entities = vec![ent(9, "Me", EntityKind::Pc, 0.0, 0.0)];
        let run = |line: &str| {
            parse_slash(
                line,
                &surface,
                &entities,
                origin(),
                None,
                None,
                Some(9),
                &[],
                kuluu_render::fishing_spot::FishingGate::Ready,
                None,
                None,
            )
        };
        for line in ["/ma \"Utsusemi: Ichi\" <me>", "/ma \"utsusemi: ichi\" <me>"] {
            assert!(
                matches!(
                    run(line),
                    SlashOutcome::Command(AgentCommand::Action {
                        kind: ActionKind::CastMagic { spell_id: 338, .. },
                        ..
                    })
                ),
                "{line}"
            );
        }
        let old = "/ma \"Utsusemi Ichi\" <me>";
        assert!(is_command_error(&run(old), old));
        for line in ["/ja \"Corsair's Roll\" <me>", "/ja \"corsair's roll\" <me>"] {
            assert_eq!(ability_action(run(line)).0, 114, "{line}");
        }
        let old = "/ja \"Corsairs Roll\" <me>";
        assert!(is_command_error(&run(old), old));
    }

    /// `/ws` takes the install's own names, and the built-in names only
    /// without an install.
    #[test]
    fn weapon_skill_words_follow_the_install_table() {
        use crate::view_native::command_surface::WeaponSkillVocabulary;
        let install = test_surface().with_weapon_skills(WeaponSkillVocabulary::new(vec![
            (31, "Rudra's Storm".into()),
            (131, "Blade: To".into()),
            (135, "Blade: Ten".into()),
        ]));
        let entities = vec![
            ent(9, "Me", EntityKind::Pc, 0.0, 0.0),
            ent(20, "Foe", EntityKind::Mob, 1.0, 0.0),
        ];
        let run = |surface: &CommandSurface, line: &str| {
            parse_slash(
                line,
                surface,
                &entities,
                origin(),
                Some(20),
                None,
                Some(9),
                &[],
                kuluu_render::fishing_spot::FishingGate::Ready,
                Some(20),
                None,
            )
        };
        let skill = |surface: &CommandSurface, line: &str| match run(surface, line) {
            SlashOutcome::Command(AgentCommand::Action {
                target_id: 20,
                kind: ActionKind::Weaponskill { skill_id },
                ..
            }) => skill_id,
            other => panic!("{line}: {other:?}"),
        };
        for (word, id) in [
            ("\"Blade: Ten\"", 135),
            ("\"blade: TEN\"", 135),
            ("\"Blade: To\"", 131),
            ("\"Rudra's Storm\"", 31),
            ("135", 135),
        ] {
            assert_eq!(skill(&install, &format!("/ws {word} <t>")), id, "{word}");
        }
        for line in [
            "/ws \"Blade Ten\" <t>",
            "/ws \"Blade\" <t>",
            "/ws Zzzqq <t>",
        ] {
            assert!(is_command_error(&run(&install, line), line), "{line}");
        }
        assert_eq!(skill(&test_surface(), "/ws \"Blade Ten\" <t>"), 135);
    }

    /// A pet ability keeps the apostrophe the built-in name drops.
    #[test]
    fn pet_words_keep_the_install_punctuation() {
        let line = "/pet \"altana's favor\" <me>";
        let out = parse_with_pet(line, Some(0x704), &[], &[15]);
        assert_eq!(ability_action(out).0, 527, "{line}");
    }

    /// The reference refused a learned spell of the other kind under
    /// `/ninjutsu` and `/song`, and a white spell under either.
    #[test]
    fn ninjutsu_and_song_cast_only_their_own_kind() {
        let known = [338, 394, 1];
        for line in [
            "/ninjutsu \"Valor Minuet\" <me>",
            "/ninjutsu \"Cure\" <me>",
            "/song \"Utsusemi: Ichi\" <me>",
            "/song \"Cure\" <me>",
        ] {
            let out = parse_knowing(line, Some(&known));
            assert!(is_command_error(&out, line), "{line}: {out:?}");
        }
    }

    /// Rows of docs/action-shorthand-observations.json for a player with no
    /// pet, no Trust and no saved set.
    #[test]
    fn equipset_names_a_zero_based_set_and_its_echo() {
        for (line, want, want_echo) in
            [("/equipset 1", 0, false), ("/equipset 200 echo", 199, true)]
        {
            match parse_knowing(line, None) {
                SlashOutcome::EquipSet { set, echo, .. } => {
                    assert_eq!((set, echo), (want, want_echo), "{line}")
                }
                other => panic!("{line}: {other:?}"),
            }
        }
    }

    #[test]
    fn lockstyleset_names_a_zero_based_set() {
        for (line, want) in [("/lockstyleset 1", 0), ("/lockstyleset 200", 199)] {
            match parse_knowing(line, None) {
                SlashOutcome::LockStyleSet { set, .. } => assert_eq!(set, want, "{line}"),
                other => panic!("{line}: {other:?}"),
            }
        }
    }

    /// A monipulator's `/monsterskill` with the skills Foot Kick and Dust
    /// Cloud learned, on a targeted Wild Rabbit in `zone`.
    fn parse_monster_line(line: &str, zone: u16, monster: bool) -> SlashOutcome {
        let entities = vec![
            ent(1, "Self", EntityKind::Pc, 0.0, 0.0),
            ent(7, "Wild Rabbit", EntityKind::Mob, 1.0, 0.0),
        ];
        let learned = [
            (257, "Foot Kick".to_string()),
            (258, "Dust Cloud".to_string()),
        ];
        parse_slash_with(
            line,
            &all_plugin_commands(),
            &test_surface(),
            &entities,
            origin(),
            Some(7),
            Some(zone),
            Some(1),
            &[],
            kuluu_render::fishing_spot::FishingGate::Ready,
            None,
            None,
            SlashFacts {
                monster_skills: monster.then_some(&learned[..]),
                ..Default::default()
            },
        )
    }

    /// docs/event-work-monstrosity-landed-check-implement-084c-w437-20261225.json,
    /// `monster_skill.reference_slash`: c2s 0x01A with ActionID 0x19 and the
    /// skill id on the targeted monster.
    #[test]
    fn monsterskill_sends_the_named_skill_for_a_monipulator() {
        let out = parse_monster_line("/monsterskill \"Foot Kick\" <t>", 100, true);
        assert!(
            matches!(
                out,
                SlashOutcome::Command(AgentCommand::Action {
                    target_id: 7,
                    target_index: 7,
                    kind: ActionKind::MonsterSkill { skill_id: 257 },
                })
            ),
            "{out:?}"
        );
        let out = parse_monster_line("/monsterskill \"foot kick\" <stnpc>", 100, true);
        assert!(
            matches!(
                out,
                SlashOutcome::OpenSubTarget {
                    action: kuluu_render::input_mode::SubTargetAction::MonsterSkill(257),
                    ..
                }
            ),
            "{out:?}"
        );
    }

    #[test]
    fn monsterskill_refuses_what_the_record_does_not_show() {
        for (line, monster) in [
            ("/monsterskill \"Foot Kick\" <t>", false),
            ("/monsterskill", true),
            ("/monsterskill \"Foot Kick\"", true),
            ("/monsterskill Zzzqq <t>", true),
        ] {
            let out = parse_monster_line(line, 100, monster);
            assert!(is_command_error(&out, line), "{line}: {out:?}");
        }
        // The reference refused a monster skill in the Feretory.
        let out = parse_monster_line("/monsterskill \"Foot Kick\" <t>", 285, true);
        assert!(
            matches!(
                out,
                SlashOutcome::Feedback(CommandFeedback::GameMessage {
                    resource: MessageResource::Errors,
                    index: error_message::CANNOT_USE_HERE,
                    ..
                })
            ),
            "{out:?}"
        );
    }

    #[test]
    fn shorthand_words_refuse_as_the_reference_does() {
        for line in [
            "/pet",
            "/pet Zzzqq",
            "/pet \"Fight\" <t>",
            "/bstpet 1",
            "/bstpet 1 <me>",
            "/monsterskill",
            "/monsterskill \"Foot Kick\" <t>",
            "/mount",
            "/mount Zzzqq",
            "/equipset",
            "/equipset 0",
            "/equipset 201",
            "/equipset 1 loud",
            "/lockstyleset zzz",
            "/lockstyleset 0",
            "/lockstyleset 201",
            "/lockstyleset 1 2",
            "/returntrust",
            "/returntrust Zzzqq",
            "/returnfaith Shantotto",
            "/macro",
            "/macro zzz",
            "/macro book",
            "/macro book 0",
        ] {
            let out = parse_knowing(line, None);
            assert!(is_command_error(&out, line), "{line}: {out:?}");
        }
        for line in ["/returntrust all", "/returnfaith all"] {
            let out = parse_knowing(line, None);
            assert!(is_silent(&out), "{line}: {out:?}");
        }
    }

    /// `/macro book N` and `/macro set N` switch the active zero-based book
    /// or set; a number past the range wraps.
    #[test]
    fn macro_book_and_set_switch_the_palette() {
        for (line, want_book, want_set) in [
            ("/macro book 1", Some(0), None),
            ("/macro book 40", Some(39), None),
            ("/macro set 1", None, Some(0)),
            ("/macro set 10", None, Some(9)),
            ("/macro book 41", Some(0), None),
            ("/macro book 43", Some(2), None),
            ("/macro book 80", Some(39), None),
            ("/macro book 003", Some(2), None),
            ("/macro set 11", None, Some(0)),
            ("/macro set 13", None, Some(2)),
            ("/macro set 20", None, Some(9)),
        ] {
            match parse_knowing(line, None) {
                SlashOutcome::MacroPalette { book, set } => {
                    assert_eq!((book, set), (want_book, want_set), "{line}")
                }
                other => panic!("{line}: {other:?}"),
            }
        }
    }

    /// The reference sends action 0 with a one in the first buffer word to each
    /// Trust's own id and index; `all` sends one per Trust, the last party
    /// slot first, and none to a player.
    #[test]
    fn return_trust_releases_each_trust_and_no_player() {
        let named = |id, act_index, name: &str| {
            let mut m = party_member(id, act_index, 0);
            m.name = Some(name.into());
            m
        };
        let party = [
            named(1, 0, "Self"),
            named(0x0106_4800, 0x0700, "Shantotto"),
            named(0x0106_4801, 0x0701, "Kupipi"),
            named(7, 9, "Friend"),
        ];
        let release = |id, index| AgentCommand::Action {
            target_id: id,
            target_index: index,
            kind: ActionKind::TrustRelease,
        };
        let run = |line: &str| {
            parse_slash_with(
                line,
                &all_plugin_commands(),
                &test_surface(),
                &[],
                origin(),
                None,
                None,
                Some(1),
                &party,
                kuluu_render::fishing_spot::FishingGate::Ready,
                None,
                None,
                SlashFacts::default(),
            )
        };
        for word in ["returnfaith", "refa", "returntrust", "retr"] {
            let SlashOutcome::Commands(all) = run(&format!("/{word} all")) else {
                panic!("/{word} all must send");
            };
            assert_eq!(
                format!("{all:?}"),
                format!(
                    "{:?}",
                    [release(0x0106_4801, 0x0701), release(0x0106_4800, 0x0700)]
                )
            );
        }
        let SlashOutcome::Command(one) = run("/refa kupipi") else {
            panic!("a named Trust must send");
        };
        assert_eq!(
            format!("{one:?}"),
            format!("{:?}", release(0x0106_4801, 0x0701))
        );
        assert!(is_command_error(&run("/refa Zzzqq"), "/refa Zzzqq"));
    }

    /// `/mount` sends the mount number of the named entry at the player.
    #[test]
    fn mount_names_select_the_mount_number() {
        for (line, number) in [
            ("/mount chocobo", 0),
            ("/mount \"Raptor\"", 1),
            ("/mount raptor", 1),
        ] {
            let out = parse_knowing(line, None);
            assert!(
                matches!(
                    out,
                    SlashOutcome::Command(AgentCommand::Action {
                        target_id: 1,
                        kind: ActionKind::Mount { mount_id },
                        ..
                    }) if mount_id == number
                ),
                "{line}: {out:?}"
            );
        }
    }

    /// The state of the player refuses a named mount before any request, in
    /// this order. A line without a name stays a command error.
    #[test]
    fn mount_is_refused_by_the_state_of_the_player() {
        let entities = vec![ent(1, "Self", EntityKind::Pc, 0.0, 0.0)];
        let parse = |line: &str, facts: SlashFacts| {
            parse_slash_with(
                line,
                &all_plugin_commands(),
                &test_surface(),
                &entities,
                origin(),
                None,
                None,
                Some(1),
                &[],
                kuluu_render::fishing_spot::FishingGate::Ready,
                None,
                None,
                facts,
            )
        };
        let facts = |healing, on_chair, mounted, costume| SlashFacts {
            healing,
            on_chair,
            mounted,
            costume,
            ..Default::default()
        };
        for (state, entry) in [
            (facts(true, true, true, true), error_message::WHILE_HEALING),
            (facts(false, true, true, true), error_message::WHILE_SITTING),
            (
                facts(false, false, true, true),
                error_message::WHILE_MOUNTED,
            ),
            (
                facts(false, false, false, true),
                error_message::WHILE_IN_COSTUME,
            ),
        ] {
            let out = parse("/mount chocobo", state);
            assert!(
                matches!(
                    out,
                    SlashOutcome::Feedback(CommandFeedback::GameMessage {
                        resource: MessageResource::Errors,
                        index,
                        ..
                    }) if index == entry
                ),
                "{entry}: {out:?}"
            );
        }
        let place = |own_status, costume| SlashFacts {
            own_status,
            costume,
            in_mog_house: true,
            ..Default::default()
        };
        let synth = ffxi_proto::decode::animation::SYNTH;
        for (state, entry) in [
            (
                place(LEGACY_FISHING_STATUS, true),
                error_message::WHILE_FISHING,
            ),
            (place(synth, true), error_message::DURING_SYNTHESIS),
            (place(0, true), error_message::WHILE_IN_COSTUME),
            (place(0, false), error_message::CANNOT_USE_HERE),
        ] {
            for line in ["/mount chocobo", "/mount nosuchmount"] {
                let out = parse(line, state);
                assert!(
                    matches!(
                        out,
                        SlashOutcome::Feedback(CommandFeedback::GameMessage {
                            resource: MessageResource::Errors,
                            index,
                            ..
                        }) if index == entry
                    ),
                    "{line}, {entry}: {out:?}"
                );
            }
        }
        let allowed = parse("/mount chocobo", SlashFacts::default());
        assert!(
            matches!(
                allowed,
                SlashOutcome::Command(AgentCommand::Action {
                    kind: ActionKind::Mount { .. },
                    ..
                })
            ),
            "{allowed:?}"
        );
        let bare = parse("/mount", facts(false, false, true, false));
        assert!(
            matches!(
                bare,
                SlashOutcome::Feedback(CommandFeedback::CommandError { .. })
            ),
            "{bare:?}"
        );
    }

    /// The install's names and kinds for the abilities the pet tests use
    /// (command metadata of the November install).
    fn pet_vocabulary() -> PetCommandVocabulary {
        use crate::view_native::command_surface::PetCommandEntry;
        let entry = |ordinal, kind, name: &str| PetCommandEntry {
            ordinal,
            kind,
            name: name.into(),
        };
        PetCommandVocabulary::new(vec![
            entry(512 + 70, 2, "Heel"),
            entry(512 + 73, 2, "Stay"),
            entry(512 + 85, 1, "Call Beast"),
            entry(512 + 89, 2, "Retreat"),
            entry(512 + 90, 2, "Release"),
            entry(1024 + 160, 18, "Foot Kick"),
            entry(1024 + 161, 18, "Dust Cloud"),
            entry(1024 + 162, 18, "Whirl Claws"),
            entry(1024 + 223, 18, "Hare Move"),
            entry(1024 + 1, 6, "Poison Nails"),
            entry(1024 + 15, 6, "Altana's Favor"),
        ])
    }

    fn parse_with_pet(line: &str, pet: Option<u16>, job: &[u16], bits: &[u16]) -> SlashOutcome {
        let entities = vec![
            ent(1, "Self", EntityKind::Pc, 0.0, 0.0),
            ent(0x704, "Pet", EntityKind::Pet, 1.0, 0.0),
        ];
        parse_slash_with(
            line,
            &all_plugin_commands(),
            &test_surface().with_pet_commands(pet_vocabulary()),
            &entities,
            origin(),
            None,
            None,
            Some(1),
            &[],
            kuluu_render::fishing_spot::FishingGate::Ready,
            None,
            pet,
            SlashFacts {
                abilities: Some(AbilityFacts { job, pet: bits }),
                ..Default::default()
            },
        )
    }

    fn is_ability_at_self(out: &SlashOutcome, id: u32) -> bool {
        matches!(
            out,
            SlashOutcome::Command(AgentCommand::Action {
                target_id: 1,
                target_index: 1,
                kind: ActionKind::JobAbility { ability_id },
            }) if *ability_id == id
        )
    }

    /// `/pet` sends a pet command or pet ability named in any case as a job
    /// ability on the typed target (rows of
    /// docs/action-shorthand-observations.json).
    #[test]
    fn pet_sends_the_named_pet_command() {
        let job = [70, 73, 85, 89, 90];
        let bits = [160, 161, 162, 223];
        for (line, id) in [
            ("/pet \"Retreat\" <me>", 89),
            ("/pet retreat <me>", 89),
            ("/pet \"Heel\" <me>", 70),
            ("/pet \"Release\" <me>", 90),
            ("/pet \"Foot Kick\" <me>", 672),
        ] {
            let out = parse_with_pet(line, Some(0x704), &job, &bits);
            assert!(is_ability_at_self(&out, id), "{line}: {out:?}");
        }
        let at_pet = parse_with_pet("/pet Heel <pet>", Some(0x704), &job, &bits);
        assert!(
            matches!(
                at_pet,
                SlashOutcome::Command(AgentCommand::Action {
                    target_id: 0x704,
                    kind: ActionKind::JobAbility { ability_id: 70 },
                    ..
                })
            ),
            "{at_pet:?}"
        );
    }

    /// Refused with the command error: no pet, no target argument, an
    /// unknown name, a pet command the job does not hold, and a job ability
    /// that is not a pet command.
    #[test]
    fn pet_refuses_what_the_reference_refused() {
        let job = [73, 85, 89, 90];
        let bits = [160];
        for (line, pet) in [
            ("/pet \"Retreat\" <me>", None),
            ("/pet \"Retreat\"", Some(0x704)),
            ("/pet Zzzqq <me>", Some(0x704)),
            ("/pet \"Heel\" <me>", Some(0x704)),
            ("/pet \"Call Beast\" <me>", Some(0x704)),
        ] {
            let out = parse_with_pet(line, pet, &job, &bits);
            assert!(is_command_error(&out, line), "{line}: {out:?}");
        }
    }

    /// `/bstpet N` sends the Nth ready move in the order of the pet bits. A
    /// pet with only blood pacts, a number out of range and a bare number are
    /// refused.
    #[test]
    fn bstpet_sends_the_numbered_ready_move() {
        let bits = [223, 160, 161, 162];
        for (line, id) in [
            ("/bstpet 1 <me>", 672),
            ("/bstpet 3 <me>", 674),
            ("/bstpet 4 <me>", 735),
        ] {
            let out = parse_with_pet(line, Some(0x704), &[], &bits);
            assert!(is_ability_at_self(&out, id), "{line}: {out:?}");
        }
        for line in [
            "/bstpet 0 <me>",
            "/bstpet 9 <me>",
            "/bstpet 1",
            "/bstpet one <me>",
        ] {
            let out = parse_with_pet(line, Some(0x704), &[], &bits);
            assert!(is_command_error(&out, line), "{line}: {out:?}");
        }
        let pacts_only = parse_with_pet("/bstpet 1 <me>", Some(0x704), &[], &[1]);
        assert!(
            is_command_error(&pacts_only, "/bstpet 1 <me>"),
            "{pacts_only:?}"
        );
    }

    /// `/lockstyle` asks, `on` and `off` change, and the bare set word locks
    /// to the current equipment. Any other argument asks.
    #[test]
    fn style_lock_words_send_their_modes() {
        for (line, expected) in [
            ("/lockstyle", StyleLockMode::Query),
            ("/lockstyle zzz", StyleLockMode::Query),
            ("/lockstyle on", StyleLockMode::On),
            ("/lockstyle off", StyleLockMode::Off),
            ("/lockstyleset", StyleLockMode::Set),
        ] {
            let out = parse_knowing(line, None);
            assert!(
                matches!(out, SlashOutcome::Command(AgentCommand::StyleLock { mode }) if mode == expected),
                "{line}: {out:?}"
            );
        }
    }

    /// `/itemsearch` sends the first argument; quotation marks join words.
    #[test]
    fn item_search_sends_the_first_argument() {
        for (line, expected) in [
            ("/itemsearch \"Onion Sword\"", "Onion Sword"),
            ("/itemsearch onion sword", "onion"),
            ("/itemsearch \"Onion Sword\" zzz", "Onion Sword"),
        ] {
            let out = parse_knowing(line, None);
            assert!(
                matches!(&out, SlashOutcome::Command(AgentCommand::ItemSearch { name }) if name == expected),
                "{line}: {out:?}"
            );
        }
        let bare = parse_knowing("/itemsearch", None);
        assert!(is_command_error(&bare, "/itemsearch"), "{bare:?}");
    }

    /// Omitting ActionShorthandPlugin leaves its words unclaimed.
    #[test]
    fn shorthand_input_is_owned_by_its_plugin() {
        let without = SlashCommandRegistry::default();
        for line in ["/mount chocobo", "/lockstyle", "/macro book 1"] {
            let out = parse_with_registry(line, &without);
            assert!(
                !matches!(out, SlashOutcome::Command(_)) && !is_silent(&out),
                "{line} must stay unclaimed without the shorthand plugin: {out:?}"
            );
        }
    }

    /// `/equipset N` and `/lockstyleset N` have one owner, the shorthand
    /// plugin: a second claim is refused, and omitting it leaves unrelated
    /// commands as they were.
    #[test]
    fn equip_set_and_lock_style_set_have_one_owner() {
        let mut without = SlashCommandRegistry::default();
        without.register("Chat", CHAT_COMMANDS).unwrap();
        let mut app = App::new();
        app.init_resource::<SlashCommandRegistry>();
        app.world_mut()
            .resource_mut::<SlashCommandRegistry>()
            .register("Chat", CHAT_COMMANDS)
            .unwrap();
        app.add_plugins(ActionShorthandPlugin);
        let mut with = app.world_mut().resource_mut::<SlashCommandRegistry>();

        for name in ["equipset", "lockstyleset"] {
            let owners: Vec<&str> = with
                .groups
                .iter()
                .filter(|(_, group)| group.iter().any(|c| c.names.contains(&name)))
                .map(|(title, _)| *title)
                .collect();
            assert_eq!(owners, ["Action shorthand"], "/{name}");
            assert!(
                !COMMANDS
                    .iter()
                    .any(|(_, group)| group.iter().any(|c| c.names.contains(&name))),
                "/{name} must not be built in"
            );
        }
        assert!(with
            .register("Second owner", ACTION_SHORTHAND_COMMANDS)
            .is_err());

        assert!(matches!(
            parse_with_registry("/equipset 1", &with),
            SlashOutcome::EquipSet { set: 0, .. }
        ));
        assert!(matches!(
            parse_with_registry("/lockstyleset 1", &with),
            SlashOutcome::LockStyleSet { set: 0, .. }
        ));
        for line in ["/equipset 1", "/lockstyleset 1"] {
            let out = parse_with_registry(line, &without);
            assert!(
                !matches!(
                    out,
                    SlashOutcome::EquipSet { .. } | SlashOutcome::LockStyleSet { .. }
                ),
                "{line}: {out:?}"
            );
        }
        for line in ["/s hello", "/p hello"] {
            assert_eq!(
                format!("{:?}", parse_with_registry(line, &without)),
                format!("{:?}", parse_with_registry(line, &with)),
                "{line} must not depend on the shorthand plugin"
            );
        }
    }

    /// `/sea` and `/search` ask for the current area, `all` for every area.
    /// Words out of the observed order name the gap. Omitting
    /// SearchCommandsPlugin leaves the words unclaimed.
    #[test]
    fn search_words_submit_the_observed_scopes() {
        use crate::view_native::text_input::{PlayerSearchSubmit, SearchFilter, SearchOrigin};
        use kuluu_snapshot::PlayerSearchScope;
        let mut app = App::new();
        app.add_plugins(SearchCommandsPlugin);
        let with = app.world().resource::<SlashCommandRegistry>();
        for (line, scope) in [
            ("/search", PlayerSearchScope::CurrentArea),
            ("/sea", PlayerSearchScope::CurrentArea),
            ("/sea all", PlayerSearchScope::World),
            ("/search ALL", PlayerSearchScope::World),
        ] {
            let out = parse_with_registry(line, with);
            let want = PlayerSearchSubmit {
                scope,
                origin: SearchOrigin::Command,
                filter: SearchFilter::default(),
                zone: None,
                name: None,
                list: crate::view_native::text_input::SearchList::Query,
            };
            assert!(
                matches!(&out, SlashOutcome::PlayerSearch(submit) if *submit == want),
                "{line}: {out:?}"
            );
        }
        for line in [
            "/sea 40-60 whm",
            "/sea whm 40-60 sch",
            "/sea whm 0",
            "/sea whm 100",
            "/sea whm 40-",
            "/sea whm Surveyfivn 99",
        ] {
            assert!(
                matches!(
                    parse_with_registry(line, with),
                    SlashOutcome::Feedback(CommandFeedback::Unimplemented { ref feature })
                        if feature == "/search"
                ),
                "{line}"
            );
        }
        let without = SlashCommandRegistry::default();
        assert!(!matches!(
            parse_with_registry("/sea", &without),
            SlashOutcome::PlayerSearch(_)
        ));
    }

    /// `/mutelist` queries the Mute List, `/recruitlist` opens an empty World
    /// result, the Friend List opens from the world, and a word with an
    /// argument stays unsupported.
    #[test]
    fn social_list_commands_open_their_views() {
        use crate::view_native::text_input::{
            PlayerSearchSubmit, SearchFilter, SearchList, SearchOrigin,
        };
        let mut app = App::new();
        app.add_plugins(SearchCommandsPlugin);
        let registry = app.world().resource::<SlashCommandRegistry>();
        for (line, list) in [
            ("/mutelist", SearchList::Mute),
            ("/mlist", SearchList::Mute),
            ("/recruitlist", SearchList::Requests(Default::default())),
            ("/rlist", SearchList::Requests(Default::default())),
        ] {
            let want = PlayerSearchSubmit {
                scope: kuluu_snapshot::PlayerSearchScope::World,
                origin: SearchOrigin::Command,
                filter: SearchFilter::default(),
                zone: None,
                name: None,
                list,
            };
            let out = parse_with_registry(line, registry);
            assert!(
                matches!(&out, SlashOutcome::PlayerSearch(submit) if *submit == want),
                "{line}: {out:?}"
            );
        }
        for line in ["/mutelist add Someone", "/mlist delete Someone"] {
            assert!(
                matches!(
                    parse_with_registry(line, registry),
                    SlashOutcome::PlayerSearch(ref s) if s.list == SearchList::Mute
                ),
                "{line}"
            );
        }
        let all = all_plugin_commands();
        for line in [
            "/blist",
            "/blist add",
            "/blist delete",
            "/blist del",
            "/blist word",
        ] {
            assert!(
                matches!(parse_with_registry(line, &all), SlashOutcome::OpenBlacklist),
                "{line}"
            );
        }
        for line in ["/blist del Shadenative", "/blist word two"] {
            assert!(
                matches!(
                    parse_with_registry(line, &all),
                    SlashOutcome::Feedback(CommandFeedback::Silent)
                ),
                "{line}"
            );
        }
        for line in ["/friendlist", "/flist"] {
            assert!(matches!(
                parse_with_registry(line, &all),
                SlashOutcome::OpenFriendList
            ));
        }
    }

    #[test]
    fn diagnostics_commands_need_their_plugin_and_one_owner_per_name() {
        let bare = SlashCommandRegistry::default();
        let mut app = App::new();
        app.add_plugins(DiagnosticsCommandsPlugin);
        let with = app.world().resource::<SlashCommandRegistry>();
        let absent = parse_with_registry("//fps 30", &bare);
        assert!(matches!(
            absent,
            SlashOutcome::Feedback(CommandFeedback::ExtensionText(_))
        ));
        assert!(!matches!(
            parse_with_registry("//fps 30", with),
            SlashOutcome::Feedback(CommandFeedback::ExtensionText(_))
        ));
        let mut dup = SlashCommandRegistry::default();
        dup.register("Debug & Tooling", DIAGNOSTICS_COMMANDS)
            .unwrap();
        assert!(dup.register("Again", DIAGNOSTICS_COMMANDS).is_err());
    }

    /// The captured filter words: `/sea whm`, `/sea 50`, `/sea 40-60`,
    /// `/sea whm 99`, `/sea sch 90-99`. A reversed range goes out as typed.
    #[test]
    fn search_words_carry_job_and_level_conditions() {
        use crate::view_native::text_input::{PlayerSearchSubmit, SearchFilter, SearchOrigin};
        use kuluu_snapshot::PlayerSearchScope;
        let mut app = App::new();
        app.add_plugins(SearchCommandsPlugin);
        let registry = app.world().resource::<SlashCommandRegistry>();
        for (line, job, levels) in [
            ("/sea whm", Some(3), None),
            ("/sea WAR", Some(1), None),
            ("/sea 50", None, Some((50, 50))),
            ("/sea 40-60", None, Some((40, 60))),
            ("/sea 60-50", None, Some((60, 50))),
            ("/sea whm 99", Some(3), Some((99, 99))),
            ("/search sch 90-99", Some(20), Some((90, 99))),
        ] {
            let out = parse_with_registry(line, registry);
            let want = PlayerSearchSubmit {
                scope: PlayerSearchScope::CurrentArea,
                origin: SearchOrigin::Command,
                filter: SearchFilter {
                    job,
                    levels,
                    name: None,
                },
                zone: None,
                name: None,
                list: crate::view_native::text_input::SearchList::Query,
            };
            assert!(
                matches!(&out, SlashOutcome::PlayerSearch(submit) if *submit == want),
                "{line}: {out:?}"
            );
        }
    }

    /// The captured name words: `/sea NAME`, `/sea all NAME`, `/sea <job>
    /// NAME`, and job and level words after `all`. A name is sent as typed.
    #[test]
    fn search_words_carry_names_and_world_conditions() {
        use crate::view_native::text_input::SearchFilter;
        use kuluu_snapshot::PlayerSearchScope::{CurrentArea, World};
        for (rest, scope, job, levels, name) in [
            ("Shadenative", CurrentArea, None, None, Some("Shadenative")),
            ("all sha", World, None, None, Some("sha")),
            (
                "whm Surveyfivn",
                CurrentArea,
                Some(3),
                None,
                Some("Surveyfivn"),
            ),
            ("all whm", World, Some(3), None, None),
            ("all 90-99", World, None, Some((90, 99)), None),
            ("all whm 90-99", World, Some(3), Some((90, 99)), None),
        ] {
            let want = SearchFilter {
                job,
                levels,
                name: name.map(str::to_string),
            };
            assert_eq!(search_words(rest), Some((scope, want)), "{rest}");
        }
    }

    /// Omitting StorageCommandsPlugin leaves its words unclaimed.
    #[test]
    fn storage_input_is_owned_by_its_plugin() {
        let without = SlashCommandRegistry::default();
        for line in ["/bank", "/sack", "/recycle"] {
            assert!(
                !matches!(
                    parse_with_registry(line, &without),
                    SlashOutcome::OpenStorage(_)
                ),
                "{line} must not open a container without the storage plugin"
            );
        }
        let mut app = App::new();
        app.add_plugins(StorageCommandsPlugin);
        let with = app.world().resource::<SlashCommandRegistry>();
        assert!(matches!(
            parse_with_registry("/sack", with),
            SlashOutcome::OpenStorage(_)
        ));
    }

    /// Outside Conflict each Ballista word prints the one refusal line.
    #[test]
    fn conflict_words_refuse_outside_conflict() {
        let mut app = App::new();
        app.add_plugins(ConflictCommandsPlugin);
        let registry = app.world().resource::<SlashCommandRegistry>();
        for line in ["/quarry", "/scout", "/sprint", "/sprint now"] {
            assert!(
                matches!(
                    parse_with_registry(line, registry),
                    SlashOutcome::Feedback(CommandFeedback::GameMessage {
                        resource: MessageResource::Errors,
                        index: error_message::ONLY_IN_CONFLICT,
                        ..
                    })
                ),
                "{line}"
            );
        }
    }

    #[test]
    fn sprint_and_scout_act_on_the_player_in_a_conflict_match() {
        let mut app = App::new();
        app.add_plugins(ConflictCommandsPlugin);
        let registry = app.world().resource::<SlashCommandRegistry>();
        let at = |line: &str, allegiance: u8| {
            let mut me = crate::view_native::text_input::text_tokens::tests::named_entity(7, "Me");
            me.act_index = 0x400;
            me.char_flags.allegiance = allegiance;
            parse_slash_with(
                line,
                registry,
                &test_surface(),
                &[me],
                origin(),
                None,
                None,
                Some(7),
                &[],
                kuluu_render::fishing_spot::FishingGate::default(),
                None,
                None,
                SlashFacts::default(),
            )
        };
        let refused = |out: &SlashOutcome| {
            matches!(
                out,
                SlashOutcome::Feedback(CommandFeedback::GameMessage {
                    resource: MessageResource::Errors,
                    index: error_message::ONLY_IN_CONFLICT,
                    ..
                })
            )
        };
        for (line, want) in [
            ("/sprint", ActionKind::Sprint),
            ("/scout", ActionKind::Scout),
        ] {
            let got = at(line, 3);
            assert!(
                matches!(
                    &got,
                    SlashOutcome::Command(AgentCommand::Action {
                        target_id: 7,
                        target_index: 0x400,
                        kind,
                    }) if kind.action_id() == want.action_id()
                ),
                "{line}: {got:?}"
            );
            assert!(refused(&at(line, 0)), "{line}");
        }
        assert!(refused(&at("/quarry", 3)));
        assert!(refused(&at("/quarry", 0)));
    }

    /// A second owner for the same party words is rejected.
    #[test]
    fn duplicate_party_command_owner_is_rejected() {
        let mut registry = SlashCommandRegistry::default();
        registry.register("Party", PARTY_COMMANDS).unwrap();
        assert!(registry.register("Party again", PARTY_COMMANDS).is_err());
        let mut app = App::new();
        app.add_plugins(PartyInteractionPlugin);
        let second = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            PartyInteractionPlugin.build(&mut app);
        }));
        assert!(
            second.is_err(),
            "a second PartyInteractionPlugin must not register"
        );
    }

    /// With an alter ego out the reference refused the invitation and sent
    /// none to the target; a party of players invites as before.
    #[test]
    fn an_invite_with_an_alter_ego_out_is_refused() {
        let invite = |party: &[kuluu_snapshot::PartyMember]| {
            parse_slash_as(
                "/pcmd add Readability",
                &empty_entities(),
                None,
                Some(4),
                party,
                None,
                None,
            )
        };
        let player = party_member(5, 50, 0);
        assert!(matches!(
            invite(&[party_member(4, 40, 0), player.clone()]),
            SlashOutcome::Command(AgentCommand::PartyInvite { .. })
        ));
        let alter_ego = party_member(0x0106_4007, 7, 0);
        assert!(matches!(
            invite(&[party_member(4, 40, 0), alter_ego]),
            SlashOutcome::Feedback(CommandFeedback::GameMessage {
                index: error_message::NOT_AUTHORIZED,
                ..
            })
        ));
    }

    #[test]
    fn party_commands_dispatch_observed_operations_and_install_alias() {
        for input in ["/pcmd add Readability", "/partycmd add Readability"] {
            assert!(matches!(
                parse_slash_t(input, &[], origin(), None, None),
                SlashOutcome::Command(AgentCommand::PartyInvite { name }) if name == "Readability"
            ));
        }
        for (input, accept) in [("/join", true), ("/decline", false)] {
            assert!(matches!(
                parse_slash_t(input, &[], origin(), None, None),
                SlashOutcome::Command(AgentCommand::PartyRespond { accept: value }) if value == accept
            ));
        }
        assert!(matches!(
            parse_slash_t("/pcmd leave", &[], origin(), None, None),
            SlashOutcome::Command(AgentCommand::PartyLeave)
        ));
        assert!(matches!(
            parse_slash_t("/pcmd breakup", &[], origin(), None, None),
            SlashOutcome::Command(AgentCommand::PartyBreakup)
        ));
    }

    #[test]
    fn bare_party_words_and_aliases_are_silent() {
        for word in ["alliancecmd", "recruit", "partyrequestcmd"] {
            assert!(matches!(
                parse_slash_t(&format!("/{word}"), &[], origin(), None, None),
                SlashOutcome::Feedback(CommandFeedback::Silent)
            ));
        }
        for alias in ["acmd", "rec", "prcmd"] {
            assert!(matches!(
                parse_slash_t(&format!("/{alias}"), &[], origin(), None, None),
                SlashOutcome::Feedback(CommandFeedback::Silent)
            ));
        }
    }

    #[test]
    fn a_request_to_join_a_blacklisted_leader_or_an_alter_ego_is_refused() {
        const ALTER_EGO: u32 = 0x0106_4007;
        let entities = vec![
            ent(4, "Me", EntityKind::Pc, 0.0, 0.0),
            ent(5, "Other", EntityKind::Pc, 1.0, 0.0),
            ent(ALTER_EGO, "Shantotto", EntityKind::Npc, 2.0, 0.0),
        ];
        let blacklist = [kuluu_snapshot::BlacklistEntryView {
            id: 9,
            name: "Blocked".into(),
        }];
        let refusal = |line: &str| {
            let out = parse_slash_with(
                line,
                &all_plugin_commands(),
                &test_surface(),
                &entities,
                origin(),
                None,
                None,
                Some(4),
                &[],
                kuluu_render::fishing_spot::FishingGate::Ready,
                None,
                None,
                SlashFacts {
                    blacklist: &blacklist,
                    ..Default::default()
                },
            );
            match out {
                SlashOutcome::Feedback(CommandFeedback::GameMessage { index, .. }) => Some(index),
                SlashOutcome::Command(AgentCommand::PartyRequest { .. }) => None,
                other => panic!("{line}: {other:?}"),
            }
        };
        for (line, entry) in [
            (
                "/prcmd add blocked",
                Some(error_message::CANNOT_REQUEST_FROM_BLACKLISTED),
            ),
            (
                "/prcmd add <me>",
                Some(error_message::CANNOT_REQUEST_THAT_PARTY),
            ),
            (
                "/prcmd add Shantotto",
                Some(error_message::CANNOT_REQUEST_THAT_PARTY),
            ),
            ("/prcmd add Other", None),
            ("/prcmd add Elsewhere", None),
        ] {
            assert_eq!(refusal(line), entry, "{line}");
        }
    }

    #[test]
    fn invite_and_autogroup_switch_their_party_flags() {
        for (line, flag, change) in [
            ("/invite", ConfigFlag::Seek, FlagChange::Toggle),
            ("/inv", ConfigFlag::Seek, FlagChange::Toggle),
            ("/invite on", ConfigFlag::Seek, FlagChange::Raise),
            ("/inv off", ConfigFlag::Seek, FlagChange::Lower),
            ("/autogroup", ConfigFlag::AutoParty, FlagChange::Toggle),
            ("/ag", ConfigFlag::AutoParty, FlagChange::Toggle),
            ("/ag on", ConfigFlag::AutoParty, FlagChange::Raise),
            ("/autogroup off", ConfigFlag::AutoParty, FlagChange::Lower),
        ] {
            let got = parse_slash_t(line, &[], origin(), None, None);
            assert!(
                matches!(
                    got,
                    SlashOutcome::Command(AgentCommand::SetConfigFlag {
                        flag: sent_flag,
                        change: sent,
                    }) if sent_flag == flag && sent == change
                ),
                "{line}: {got:?}"
            );
        }
    }

    #[test]
    fn invite_with_a_name_is_a_command_error() {
        for line in ["/invite Readability", "/inv Readability"] {
            let got = parse_slash_t(line, &[], origin(), None, None);
            assert!(is_command_error(&got, line), "{line}: {got:?}");
        }
    }

    #[test]
    fn vote_outside_one_to_eight_is_a_command_error() {
        for line in ["/vote 9", "/vote 0", "/vote 300"] {
            let got = parse_slash_t(line, &[], origin(), None, None);
            assert!(is_command_error(&got, line), "{line}: {got:?}");
        }
        assert!(matches!(
            parse_slash_t("/vote 8", &[], origin(), None, None),
            SlashOutcome::Command(AgentCommand::PartyPollVote { choice: 8, .. })
        ));
    }

    #[test]
    fn alliance_add_sends_the_invite_and_other_forms_stay_unsupported() {
        assert!(matches!(
            parse_slash_t("/acmd add Other", &[], origin(), None, None),
            SlashOutcome::Command(AgentCommand::AllianceInvite { name }) if name == "Other"
        ));
        assert!(matches!(
            parse_slash_t("/alliancecmd ADD Other", &[], origin(), None, None),
            SlashOutcome::Command(AgentCommand::AllianceInvite { .. })
        ));
        assert!(matches!(
            parse_slash_t("/acmd leader Other", &[], origin(), None, None),
            SlashOutcome::Command(AgentCommand::AllianceLeader { name }) if name == "Other"
        ));
        assert!(matches!(
            parse_slash_t("/acmd kick Other", &[], origin(), None, None),
            SlashOutcome::Command(AgentCommand::AllianceKick { name }) if name == "Other"
        ));
        assert!(matches!(
            parse_slash_t("/acmd leave", &[], origin(), None, None),
            SlashOutcome::Command(AgentCommand::AllianceLeave)
        ));
        for input in ["/acmd add", "/acmd add A B"] {
            assert!(matches!(
                parse_slash_t(input, &[], origin(), None, None),
                SlashOutcome::Feedback(CommandFeedback::Unimplemented { .. })
            ));
        }
    }

    #[test]
    fn looter_sends_the_first_name_and_refuses_a_missing_one() {
        assert!(matches!(
            parse_slash_t("/pcmd looter Two Three", &[], origin(), None, None),
            SlashOutcome::Command(AgentCommand::PartyQuartermaster { name }) if name == "Two"
        ));
        assert!(matches!(
            parse_slash_t("/acmd looter Two", &[], origin(), None, None),
            SlashOutcome::Command(AgentCommand::AllianceQuartermaster { name }) if name == "Two"
        ));
        for input in ["/pcmd looter", "/acmd looter"] {
            assert!(matches!(
                parse_slash_t(input, &[], origin(), None, None),
                SlashOutcome::Feedback(CommandFeedback::CommandErrorWithCause { cause: 101, echo })
                    if echo == input
            ));
        }
    }

    #[test]
    fn alliance_breakup_sends_for_the_alliance_leader_only() {
        let breakup = |leads| {
            let own = kuluu_snapshot::PartyMember {
                is_alliance_leader: leads,
                ..leading(1)
            };
            parse_slash(
                "/acmd breakup",
                &test_surface(),
                &[],
                origin(),
                None,
                None,
                Some(1),
                &[own],
                kuluu_render::fishing_spot::FishingGate::Ready,
                None,
                None,
            )
        };
        assert!(matches!(
            breakup(true),
            SlashOutcome::Command(AgentCommand::AllianceBreakup)
        ));
        assert!(is_silent(&breakup(false)));
    }

    #[test]
    fn typed_numbers_take_the_four_forms_and_refuse_other_words() {
        for (word, value) in [
            ("0", 0),
            ("100", 100),
            ("0x1f", 0x1F),
            ("$1F", 0x1F),
            ("%101", 5),
            ("4294967297", 1),
        ] {
            assert_eq!(typed_number(word), Some(value), "{word}");
        }
        for word in ["", "0x", "$", "%2", "12a", "-1", "abc"] {
            assert_eq!(typed_number(word), None, "{word}");
        }
    }

    #[test]
    fn party_request_remove_withdraws_the_request() {
        assert!(matches!(
            parse_slash_t("/prcmd remove Other", &[], origin(), None, None),
            SlashOutcome::Command(AgentCommand::PartyRequestRemove { name }) if name == "Other"
        ));
    }

    #[test]
    fn party_request_add_sends_the_request() {
        assert!(matches!(
            parse_slash_t("/partyrequestcmd add Other", &[], origin(), None, None),
            SlashOutcome::Command(AgentCommand::PartyRequest { name }) if name == "Other"
        ));
        assert!(matches!(
            parse_slash_t("/prcmd ADD Other", &[], origin(), None, None),
            SlashOutcome::Command(AgentCommand::PartyRequest { .. })
        ));
        assert!(matches!(
            parse_slash_t("/prcmd add", &[], origin(), None, None),
            SlashOutcome::Feedback(CommandFeedback::Unimplemented { .. })
        ));
    }

    #[test]
    fn poll_commands_send_requests_and_vote_question_mark_is_local() {
        for input in ["/nominate", "/propose"] {
            assert!(matches!(
                parse_slash_t(input, &[], origin(), None, None),
                SlashOutcome::Command(AgentCommand::PartyPollPropose { text, audience: 5 }) if text.is_empty()
            ));
        }
        assert!(matches!(
            parse_slash_t("/nominate \"Pick one\" Red Blue", &[], origin(), None, None),
            SlashOutcome::Command(AgentCommand::PartyPollPropose { text, .. })
                if text == "\"Pick one\" Red Blue"
        ));
        assert!(matches!(
            parse_slash_t("/vote", &[], origin(), None, None),
            SlashOutcome::Command(AgentCommand::PartyPollVote {
                choice: 0,
                proposer: None
            })
        ));
        assert!(matches!(
            parse_slash_t("/vote 2", &[], origin(), None, None),
            SlashOutcome::Command(AgentCommand::PartyPollVote {
                choice: 2,
                proposer: None
            })
        ));
        assert!(matches!(
            parse_slash_t("/vote ?", &[], origin(), None, None),
            SlashOutcome::Feedback(CommandFeedback::CommandError { echo }) if echo == "/vote ?"
        ));
    }

    fn parse_in_mode(line: &str, chat_mode_prefix: Option<&str>) -> SlashOutcome {
        let facts = SlashFacts {
            chat_mode_prefix,
            ..SlashFacts::default()
        };
        parse_with_facts(line, &[], facts)
    }

    #[test]
    fn a_proposal_takes_its_audience_from_the_word_or_the_chat_mode() {
        for (line, mode, audience, text) in [
            ("/propose party Go? Yes No", "/say ", 1, "Go? Yes No"),
            ("/propose sh", "/say ", 6, ""),
            ("/nominate l2 Go?", "/shout ", 3, "Go?"),
            ("/propose Go? Yes", "/party ", 1, "Go? Yes"),
            ("/propose Go?", "/linkshell ", 2, "Go?"),
            ("/propose Go?", "/linkshell2 ", 3, "Go?"),
            ("/propose Go?", "/unity ", 5, "Go?"),
            ("/propose s Go?", "/tell ", 5, "Go?"),
        ] {
            let outcome = parse_in_mode(line, Some(mode));
            assert!(
                matches!(&outcome, SlashOutcome::Command(AgentCommand::PartyPollPropose { text: sent, audience: to })
                    if sent == text && *to == audience),
                "{line} in {mode}"
            );
        }
        for (line, mode) in [("/propose t Go?", "/say "), ("/propose Go?", "/tell ")] {
            assert!(
                matches!(
                    parse_in_mode(line, Some(mode)),
                    SlashOutcome::Feedback(feedback) if feedback == CommandFeedback::game_message(
                        MessageResource::System,
                        system_message::NOT_IN_CHAT_MODE,
                    )
                ),
                "{line} in {mode}"
            );
        }
    }

    #[test]
    fn a_vote_can_name_the_proposer() {
        for (line, choice, name) in [
            ("/vote Shadecheck", 0, "Shadecheck"),
            ("/vote Shadecheck 3", 3, "Shadecheck"),
        ] {
            assert!(
                matches!(
                    parse_in_mode(line, None),
                    SlashOutcome::Command(AgentCommand::PartyPollVote { choice: sent, proposer: Some(to) })
                        if sent == choice && to == name
                ),
                "{line}"
            );
        }
        for line in [
            "/vote Shadecheck 9",
            "/vote Abcdefghijklmnop",
            "/vote 2 3",
            "/vote A 1 2",
        ] {
            assert!(
                matches!(
                    parse_in_mode(line, None),
                    SlashOutcome::Feedback(CommandFeedback::CommandError { echo }) if echo == line
                ),
                "{line}"
            );
        }
    }

    #[test]
    fn kick_and_leader_send_the_first_name_and_refuse_a_missing_one() {
        for input in ["/pcmd kick One", "/pcmd kick One Two"] {
            assert!(matches!(
                parse_slash_t(input, &[], origin(), None, None),
                SlashOutcome::Command(AgentCommand::PartyKick { name }) if name == "One"
            ));
        }
        assert!(matches!(
            parse_slash_t("/pcmd leader one", &[], origin(), None, None),
            SlashOutcome::Command(AgentCommand::PartyLeader { name }) if name == "one"
        ));
        for input in ["/pcmd kick", "/pcmd leader"] {
            assert!(matches!(
                parse_slash_t(input, &[], origin(), None, None),
                SlashOutcome::Feedback(CommandFeedback::CommandErrorWithCause { cause: 101, echo })
                    if echo == input
            ));
        }
    }

    #[test]
    fn malformed_party_commands_cannot_send_a_different_operation() {
        for input in [
            "/pcmd",
            "/pcmd add",
            "/pcmd add One Two",
            "/pcmd leave One",
            "/pcmd breakup One",
            "/join One",
            "/decline One",
        ] {
            assert!(
                is_silent(&parse_slash_t(input, &[], origin(), None, None)),
                "{input}"
            );
        }
    }
    /// `/targetnpc` selects the F8 choice, not the nearest non-player by
    /// distance alone, and selects it again instead of cycling.
    #[test]
    fn targetnpc_selects_the_f8_choice_without_cycling() {
        let entities = vec![
            ent(1, "Forest Funguar", EntityKind::Mob, 1.0, 2.0),
            ent(2, "Carrion Worm", EntityKind::Mob, 27.0, 6.0),
            ent(3, "Ding Bats", EntityKind::Mob, 31.0, 0.0),
        ];
        let parse = |current_target, nearest_non_player| {
            parse_slash_with(
                "/targetnpc",
                &all_plugin_commands(),
                &test_surface(),
                &entities,
                origin(),
                current_target,
                None,
                None,
                &[],
                kuluu_render::fishing_spot::FishingGate::Ready,
                None,
                None,
                SlashFacts {
                    nearest_non_player,
                    ..Default::default()
                },
            )
        };
        for current in [None, Some(1), Some(2), Some(3)] {
            assert!(matches!(
                parse(current, Some(2)),
                SlashOutcome::SetTarget(Some(2))
            ));
        }
        assert!(is_silent(&parse(Some(2), None)));
    }

    #[cfg(feature = "enhanced-targetname")]
    #[test]
    fn targetname_targets_the_named_entity() {
        let entities = vec![
            ent(1, "Goblin", EntityKind::Mob, 3.0, 0.0),
            ent(2, "Mairee", EntityKind::Npc, 5.0, 0.0),
            ent(3, "Chocobo", EntityKind::Npc, 7.0, 0.0),
            ent(4, "Mairee", EntityKind::Pc, 1.0, 0.0),
        ];
        // Case-insensitive exact match; a PC with the same name is not a target.
        assert!(matches!(
            parse_slash_t("//targetname mairee", &entities, origin(), None, None),
            SlashOutcome::SetTarget(Some(2))
        ));
        assert!(matches!(
            parse_slash_t("//targetname CHOCOBO", &entities, origin(), None, None),
            SlashOutcome::SetTarget(Some(3))
        ));
    }

    #[cfg(feature = "enhanced-targetname")]
    #[test]
    fn targetname_picks_the_nearest_of_same_named() {
        let entities = vec![
            ent(1, "Chocobo", EntityKind::Npc, 9.0, 0.0),
            ent(2, "Chocobo", EntityKind::Npc, 2.0, 0.0),
            ent(3, "Goblin", EntityKind::Mob, 1.0, 0.0),
        ];
        assert!(matches!(
            parse_slash_t("//targetname Chocobo", &entities, origin(), None, None),
            SlashOutcome::SetTarget(Some(2))
        ));
    }

    #[cfg(feature = "enhanced-targetname")]
    #[test]
    fn targetname_passes_over_what_the_cursor_ignores() {
        let mut alter_ego = ent(1, "Mairee", EntityKind::Npc, 2.0, 0.0);
        alter_ego.char_flags.trust = true;
        let entities = vec![alter_ego, ent(2, "Mairee", EntityKind::Npc, 9.0, 0.0)];
        let snapshot = kuluu_snapshot::SceneSnapshot {
            entities: entities.clone(),
            ..Default::default()
        };
        let facts = SlashFacts {
            cursor_ignores: Some((
                kuluu_render::target_state::CursorIgnores {
                    hidden_alter_egos: true,
                    ..Default::default()
                },
                &snapshot,
            )),
            ..Default::default()
        };
        assert!(matches!(
            parse_with_facts("//targetname Mairee", &entities, facts),
            SlashOutcome::SetTarget(Some(2))
        ));
    }

    #[cfg(feature = "enhanced-targetname")]
    #[test]
    fn targetname_reports_misses() {
        let entities = vec![ent(1, "Goblin", EntityKind::Mob, 3.0, 0.0)];
        match parse_slash_t("//targetname Mairee", &entities, origin(), None, None) {
            SlashOutcome::Feedback(CommandFeedback::ExtensionText(msg)) => {
                assert!(msg.contains("no Mairee"), "{msg}")
            }
            other => panic!("expected a system message, got {other:?}"),
        }
        match parse_slash_t("//targetname", &entities, origin(), None, None) {
            SlashOutcome::Feedback(CommandFeedback::ExtensionText(msg)) => {
                assert!(msg.contains("usage"), "{msg}")
            }
            other => panic!("expected a usage message, got {other:?}"),
        }
    }

    #[test]
    fn dig_targets_self() {
        let mut me = ent(42, "Me", EntityKind::Pc, 0.0, 0.0);
        me.act_index = 7;
        let entities = vec![me, ent(1, "Goblin", EntityKind::Mob, 3.0, 0.0)];
        let outcome = parse_slash(
            "/dig",
            &test_surface(),
            &entities,
            origin(),
            Some(1),
            None,
            Some(42),
            &[],
            kuluu_render::fishing_spot::FishingGate::Ready,
            None,
            None,
        );
        assert!(matches!(
            outcome,
            SlashOutcome::Command(AgentCommand::Action {
                target_id: 42,
                target_index: 7,
                kind: ActionKind::ChocoboDig,
            })
        ));
    }
    const RIDING_ON_STONE: crate::view_native::dig_gate::DigFacts =
        crate::view_native::dig_gate::DigFacts {
            on_chocobo: true,
            chocobo_index: 0,
            ground_refused: true,
            s_zone: false,
            in_conflict: false,
        };

    #[test]
    fn a_silent_dig_gate_sends_and_prints_nothing() {
        let entities = vec![ent(42, "Me", EntityKind::Pc, 0.0, 0.0)];
        for facts in [
            SlashFacts {
                in_mog_house: true,
                dig: Some(RIDING_ON_STONE),
                ..Default::default()
            },
            SlashFacts {
                dig: Some(crate::view_native::dig_gate::DigFacts {
                    on_chocobo: false,
                    ..RIDING_ON_STONE
                }),
                ..Default::default()
            },
            SlashFacts {
                dig: Some(crate::view_native::dig_gate::DigFacts {
                    ground_refused: false,
                    in_conflict: true,
                    ..RIDING_ON_STONE
                }),
                ..Default::default()
            },
        ] {
            let outcome = parse_with_facts("/dig", &entities, facts);
            assert!(
                matches!(outcome, SlashOutcome::Feedback(CommandFeedback::Silent)),
                "{outcome:?}"
            );
        }
    }

    /// The reference prints "You cannot dig here." in mode 123 and sends no action when the
    /// ground refuses (kuluu-next-yqoc).
    #[test]
    fn dig_refused_ground_prints_the_refusal_and_sends_nothing() {
        let entities = vec![ent(42, "Me", EntityKind::Pc, 0.0, 0.0)];
        let outcome = parse_with_facts(
            "/dig",
            &entities,
            SlashFacts {
                dig: Some(RIDING_ON_STONE),
                ..Default::default()
            },
        );
        assert!(matches!(
            outcome,
            SlashOutcome::Feedback(CommandFeedback::ModeLine { log_mode: 123, ref text })
                if text == "You cannot dig here."
        ));
    }

    #[test]
    fn dismount_targets_self() {
        let mut me = ent(42, "Me", EntityKind::Pc, 0.0, 0.0);
        me.act_index = 7;
        let entities = vec![me, ent(1, "Chocobo", EntityKind::Mob, 3.0, 0.0)];
        let outcome = parse_slash(
            "/dismount",
            &test_surface(),
            &entities,
            origin(),
            Some(1),
            None,
            Some(42),
            &[],
            kuluu_render::fishing_spot::FishingGate::Ready,
            None,
            None,
        );
        assert!(matches!(
            outcome,
            SlashOutcome::Command(AgentCommand::Action {
                target_id: 42,
                target_index: 7,
                kind: ActionKind::Dismount,
            })
        ));
    }

    /// The numbers the reference sent: 1 for `on`, 0 for `off` and 2 for the
    /// command alone or another word, `ON` included.
    #[test]
    fn blockaid_sends_the_observed_number_at_self() {
        let mut me = ent(42, "Me", EntityKind::Pc, 0.0, 0.0);
        me.act_index = 7;
        let entities = vec![me];
        for (line, want) in [
            ("/blockaid", 2),
            ("/blockaid on", 1),
            ("/blockaid off", 0),
            ("/blockaid zzz", 2),
            ("/blockaid ON", 2),
        ] {
            let outcome = parse_slash(
                line,
                &test_surface(),
                &entities,
                origin(),
                None,
                None,
                Some(42),
                &[],
                kuluu_render::fishing_spot::FishingGate::Ready,
                None,
                None,
            );
            assert!(
                matches!(
                    outcome,
                    SlashOutcome::Command(AgentCommand::Action {
                        target_id: 42,
                        target_index: 7,
                        kind: ActionKind::Blockaid { status_id },
                    }) if status_id == want
                ),
                "{line}"
            );
        }
    }

    /// `/targetbnpc` selects the monster the nearest rule picks, the same one on
    /// a repeat, and prints nothing with no monster ahead (kuluu-next-nhp9.1).
    #[test]
    fn targetbnpc_selects_the_nearest_monster_ahead_each_time() {
        let entities = vec![
            ent(1, "Vendor", EntityKind::Npc, 2.0, 0.0),
            ent(2, "Goblin", EntityKind::Mob, 8.0, 0.0),
        ];
        let facts = SlashFacts {
            nearest_enemy: Some(2),
            ..Default::default()
        };
        for _ in 0..2 {
            let out = parse_with_facts("/targetbnpc", &entities, facts);
            assert!(matches!(out, SlashOutcome::SetTarget(Some(2))), "{out:?}");
        }
        let none = parse_with_facts("/targetbnpc", &entities, SlashFacts::default());
        assert!(is_silent(&none), "{none:?}");
    }
    #[test]
    fn sq_dist_is_3d_euclidean() {
        let a = WireVec3 {
            x: 0.0,
            y: 0.0,
            z: 0.0,
        };
        let b = WireVec3 {
            x: 3.0,
            y: 4.0,
            z: 12.0,
        };
        assert_eq!(sq_dist(a, b), 169.0);
    }

    #[test]
    fn a_bare_slash_and_an_unknown_word_print_nothing() {
        for line in ["/", "/blarg", "/blarg with words"] {
            let out = parse_slash_t(line, &empty_entities(), origin(), None, None);
            assert!(is_silent(&out), "{line}: {out:?}");
        }
    }

    /// The reference does nothing for `/Say hello`, `/SAY hello`, `/Item` and
    /// `/Wave`, so a capital letter makes an unknown word.
    #[test]
    fn a_retail_word_in_another_case_is_an_unknown_word() {
        for line in ["/Say hello", "/SAY hello", "/Item", "/Wave", "/Attack"] {
            let out = parse_slash_t(line, &empty_entities(), origin(), Some(7), None);
            assert!(is_silent(&out), "{line}: {out:?}");
        }
    }

    #[test]
    fn map_and_alias_open_map_menu() {
        for slash in ["/map", "/map"] {
            assert!(
                matches!(
                    parse_slash_t(slash, &empty_entities(), origin(), None, None),
                    SlashOutcome::OpenMap
                ),
                "{slash} should open the Map menu"
            );
        }
        assert!(
            matches!(
                parse_slash_t("/map foo", &empty_entities(), origin(), None, None),
                SlashOutcome::OpenMap
            ),
            "the reference opens the map whatever follows the word"
        );
    }

    #[cfg(debug_assertions)]
    #[test]
    fn widescan_requests_list() {
        for slash in ["\u{002F}\u{002F}widescan", "\u{002F}\u{002F}wscan"] {
            assert!(
                matches!(
                    parse_slash_t(slash, &empty_entities(), origin(), None, None),
                    SlashOutcome::Widescan
                ),
                "{slash} should fire a wide-scan request"
            );
        }
    }

    /// The Widescan variant only exists under debug_assertions (the /widescan
    /// command is dev-only), so this guard compiles in the same profile.
    #[cfg(debug_assertions)]
    #[test]
    fn ws_alias_stays_weaponskill() {
        assert!(
            !matches!(
                parse_slash_t(
                    "/weaponskill Fast Blade",
                    &empty_entities(),
                    origin(),
                    None,
                    None
                ),
                SlashOutcome::Widescan
            ),
            "/ws must remain the weaponskill command, not widescan"
        );
    }

    #[test]
    fn linkshell_and_unity_aliases_preserve_typed_channel_intent_until_submit() {
        use kuluu_render::input_mode::ChatComposeChannel as Channel;
        for (aliases, expected) in [
            (["linkshell", "l"], Channel::Linkshell1),
            (["linkshell2", "l2"], Channel::Linkshell2),
            (["unity", "u"], Channel::Unity),
        ] {
            for alias in aliases {
                let outcome = parse_slash_t(&format!("/{alias} body"), &[], origin(), None, None);
                assert!(
                    matches!(outcome, SlashOutcome::SendChatChannel { channel, text } if channel == expected && text == "body")
                );
                for suffix in ["", "   "] {
                    let line = format!("/{alias}{suffix}");
                    assert!(is_command_error(
                        &parse_slash_t(&line, &[], origin(), None, None),
                        &line
                    ));
                }
            }
        }
    }

    #[test]
    fn translate_takes_one_term_and_at_most_one_language() {
        use ffxi_proto::translate::TermLanguage;
        for (line, from) in [
            ("/translate Cure", TermLanguage::English),
            ("/translate cure en", TermLanguage::English),
            ("/translate cure english", TermLanguage::English),
            ("/translate cure ja", TermLanguage::Japanese),
            ("/translate cure Japanese", TermLanguage::Japanese),
        ] {
            let outcome = parse_slash_t(line, &[], origin(), None, None);
            assert!(
                matches!(&outcome, SlashOutcome::Command(AgentCommand::Translate { term, from: f })
                    if term.eq_ignore_ascii_case("cure") && *f == from),
                "{line}: {outcome:?}"
            );
        }
        for line in [
            "/translate",
            "/translate cure en ja",
            "/translate cure japanese english",
        ] {
            assert!(
                is_command_error(&parse_slash_t(line, &[], origin(), None, None), line),
                "{line}"
            );
        }
    }

    #[test]
    fn translate_takes_a_quoted_name_or_the_first_word() {
        use ffxi_proto::translate::TermLanguage;
        for (line, want) in [
            ("/translate \"Onion Sword\"", "Onion Sword"),
            ("/translate \"ONION SWORD\"", "ONION SWORD"),
            ("/translate onion sword", "onion"),
        ] {
            let outcome = parse_slash_t(line, &[], origin(), None, None);
            assert!(
                matches!(&outcome, SlashOutcome::Command(AgentCommand::Translate { term, from })
                    if term == want && *from == TermLanguage::English),
                "{line}: {outcome:?}"
            );
        }
    }

    #[test]
    fn party_chat_with_text() {
        let out = parse_slash_t(
            "/party hello world",
            &empty_entities(),
            origin(),
            None,
            None,
        );
        match out {
            SlashOutcome::Command(AgentCommand::Chat { kind, text }) => {
                assert_eq!(kind, 4);
                assert_eq!(text, "hello world");
            }
            other => panic!("expected /p Chat, got {other:?}"),
        }
    }

    #[test]
    fn chat_commands_without_text_are_command_errors() {
        for line in ["/party", "/p", "/say", "/shout", "/emote"] {
            let out = parse_slash_t(line, &empty_entities(), origin(), None, None);
            assert!(is_command_error(&out, line), "{line}: {out:?}");
        }
    }

    #[test]
    fn tell_requires_name_and_text() {
        let out = parse_slash_t(
            "/tell Bob hi there",
            &empty_entities(),
            origin(),
            None,
            None,
        );
        match out {
            SlashOutcome::Command(AgentCommand::Tell { to, text }) => {
                assert_eq!(to, "Bob");
                assert_eq!(text, "hi there");
            }
            other => panic!("expected Tell, got {other:?}"),
        }

        for line in ["/tell", "/t", "/tell Bob"] {
            let out = parse_slash_t(line, &empty_entities(), origin(), None, None);
            assert!(is_command_error(&out, line), "{line}: {out:?}");
        }
    }

    #[test]
    fn tell_takes_a_name_of_fifteen_letters_and_refuses_sixteen() {
        let parse = |line| parse_slash_t(line, &empty_entities(), origin(), None, None);
        assert!(matches!(
            parse("/tell Abcdefghijklmno hi"),
            SlashOutcome::Command(AgentCommand::Tell { .. })
        ));
        let line = "/tell Abcdefghijklmnop hi";
        assert!(is_command_error(&parse(line), line));
    }

    #[test]
    fn follow_with_name_resolves_to_id() {
        let entities = vec![
            ent(101, "Bob", EntityKind::Pc, 0.0, 0.0),
            ent(102, "Bobble", EntityKind::Npc, 5.0, 5.0),
        ];
        let out = parse_slash_t("/follow Bob", &entities, origin(), None, None);
        match out {
            SlashOutcome::Command(AgentCommand::Follow { target_id, .. }) => {
                assert_eq!(target_id, 101);
            }
            other => panic!("expected Follow, got {other:?}"),
        }
    }

    #[test]
    fn debug_no_args_dumps_target_and_nearby() {
        let entities = vec![
            ent(101, "Self", EntityKind::Pc, 0.0, 0.0),
            ent(202, "NearMob", EntityKind::Mob, 2.0, 0.0),
            ent(303, "FarNpc", EntityKind::Npc, 50.0, 50.0),
        ];
        let out = parse_slash_t(
            "\u{002F}\u{002F}debug",
            &entities,
            origin(),
            Some(202),
            None,
        );
        match out {
            SlashOutcome::Feedback(CommandFeedback::ExtensionText(s)) => {
                assert!(s.contains("target:"), "no target line: {s}");
                assert!(s.contains("NearMob"), "target name not in output: {s}");
                assert!(s.contains("nearby"), "nearby header missing: {s}");

                assert!(s.contains("(self)"), "self marker missing: {s}");

                assert!(s.contains("FarNpc"), "far entity missing: {s}");
            }
            other => panic!("expected SystemMessage, got {other:?}"),
        }
    }

    #[test]
    fn debug_with_name_dumps_single_entity_detail() {
        let mut e = ent(202, "Goblin", EntityKind::Mob, 3.0, 4.0);
        e.hp_pct = Some(42);
        let entities = vec![e];
        let out = parse_slash_t(
            "\u{002F}\u{002F}debug Goblin",
            &entities,
            origin(),
            None,
            None,
        );
        match out {
            SlashOutcome::Feedback(CommandFeedback::ExtensionText(s)) => {
                assert!(s.contains("Goblin"), "name missing: {s}");
                assert!(s.contains("id=202"), "id missing: {s}");
                assert!(s.contains("42%"), "hp missing: {s}");

                assert!(s.contains("dist=5.00y"), "distance wrong: {s}");
            }
            other => panic!("expected SystemMessage, got {other:?}"),
        }
    }

    #[test]
    fn debug_heights_subcommand_still_works() {
        let out = parse_slash_t(
            "\u{002F}\u{002F}debug heights",
            &empty_entities(),
            origin(),
            None,
            None,
        );
        assert!(matches!(out, SlashOutcome::DebugHeights));
        let out = parse_slash_t(
            "\u{002F}\u{002F}dbg h",
            &empty_entities(),
            origin(),
            None,
            None,
        );
        assert!(matches!(out, SlashOutcome::DebugHeights));
    }

    #[test]
    fn follow_no_name_uses_current_target() {
        let out = parse_slash_t("/follow", &empty_entities(), origin(), Some(42), None);
        match out {
            SlashOutcome::Command(AgentCommand::Follow { target_id, .. }) => {
                assert_eq!(target_id, 42);
            }
            other => panic!("expected Follow, got {other:?}"),
        }
    }

    /// The reference follows the selected player for the typed `<t>`.
    #[test]
    fn follow_t_uses_the_current_target() {
        let entities = vec![ent(101, "Bob", EntityKind::Pc, 0.0, 0.0)];
        for line in ["/follow <t>", "/follow <T>"] {
            match parse_slash_t(line, &entities, origin(), Some(101), None) {
                SlashOutcome::Command(AgentCommand::Follow { target_id, .. }) => {
                    assert_eq!(target_id, 101, "{line}");
                }
                other => panic!("{line}: {other:?}"),
            }
        }
    }

    #[test]
    fn follow_without_anyone_to_follow_is_a_command_error() {
        for line in ["/follow", "/follow <t>", "/follow Zzzqq"] {
            let out = parse_slash_t(line, &empty_entities(), origin(), None, None);
            assert!(is_command_error(&out, line), "{line}: {out:?}");
        }
    }

    #[test]
    fn target_clears_with_no_arg() {
        let out = parse_slash_t("/target", &empty_entities(), origin(), Some(7), None);
        assert!(matches!(out, SlashOutcome::SetTarget(None)));
    }

    /// `/target <me>` selects the player; the Target window then opens on the own name
    /// (kuluu-next-1yjl.75, reference frame T10a).
    #[test]
    fn target_me_selects_the_player() {
        let entities = vec![ent(8, "Shadenative", EntityKind::Pc, 0.0, 0.0)];
        for line in ["/target <me>", "/ta <ME>"] {
            let out = parse_slash_as(line, &entities, None, Some(8), &[], None, None);
            assert!(
                matches!(out, SlashOutcome::SetTarget(Some(8))),
                "{line}: {out:?}"
            );
        }
        let out = parse_slash_as("/target <me>", &entities, None, None, &[], None, None);
        assert!(is_silent(&out), "{out:?}");
    }

    #[test]
    fn logout_no_arg_toggles_and_chains_heal_on() {
        match parse_slash_t("/logout", &empty_entities(), origin(), None, None) {
            SlashOutcome::Commands(cmds) => {
                assert_eq!(cmds.len(), 2, "expected [ReqLogout, Heal], got {cmds:?}");
                assert!(
                    matches!(
                        cmds[0],
                        AgentCommand::ReqLogout {
                            kind: ReqLogoutKind::LogoutToggle
                        }
                    ),
                    "first cmd must be ReqLogout(LogoutToggle), got {:?}",
                    cmds[0]
                );
                assert!(
                    matches!(cmds[1], AgentCommand::Heal { mode: HealMode::On }),
                    "second cmd must be Heal(On), got {:?}",
                    cmds[1]
                );
            }
            other => panic!("expected Commands([ReqLogout, Heal]), got {other:?}"),
        }
    }

    #[test]
    fn logout_on_chains_heal_logout_off_does_not() {
        match parse_slash_t("/logout on", &empty_entities(), origin(), None, None) {
            SlashOutcome::Commands(cmds) => {
                assert_eq!(cmds.len(), 2);
                assert!(matches!(
                    cmds[0],
                    AgentCommand::ReqLogout {
                        kind: ReqLogoutKind::LogoutOn
                    }
                ));
                assert!(matches!(cmds[1], AgentCommand::Heal { mode: HealMode::On }));
            }
            other => panic!("expected Commands([ReqLogout(On), Heal]), got {other:?}"),
        }

        match parse_slash_t("/logout off", &empty_entities(), origin(), None, None) {
            SlashOutcome::Command(AgentCommand::ReqLogout { kind }) => {
                assert_eq!(kind, ReqLogoutKind::LogoutOff);
            }
            other => panic!("expected single Command(ReqLogout(Off)), got {other:?}"),
        }
    }

    #[test]
    fn shutdown_no_arg_toggles_and_chains_heal_on() {
        match parse_slash_t("/shutdown", &empty_entities(), origin(), None, None) {
            SlashOutcome::Commands(cmds) => {
                assert_eq!(cmds.len(), 2);
                assert!(matches!(
                    cmds[0],
                    AgentCommand::ReqLogout {
                        kind: ReqLogoutKind::ShutdownToggle
                    }
                ));
                assert!(matches!(cmds[1], AgentCommand::Heal { mode: HealMode::On }));
            }
            other => panic!("expected Commands, got {other:?}"),
        }
    }

    #[test]
    fn shutdown_on_chains_heal_shutdown_off_does_not() {
        match parse_slash_t("/shutdown on", &empty_entities(), origin(), None, None) {
            SlashOutcome::Commands(cmds) => {
                assert_eq!(cmds.len(), 2);
                assert!(matches!(
                    cmds[0],
                    AgentCommand::ReqLogout {
                        kind: ReqLogoutKind::ShutdownOn
                    }
                ));
                assert!(matches!(cmds[1], AgentCommand::Heal { mode: HealMode::On }));
            }
            other => panic!("expected Commands, got {other:?}"),
        }
        match parse_slash_t("/shutdown off", &empty_entities(), origin(), None, None) {
            SlashOutcome::Command(AgentCommand::ReqLogout { kind }) => {
                assert_eq!(kind, ReqLogoutKind::ShutdownOff);
            }
            other => panic!("expected single Command(ReqLogout(ShutdownOff)), got {other:?}"),
        }
    }

    /// Under Costume the reference refuses `/equip` and `/item` with one mode-123 line
    /// and sends nothing (kuluu-next-m6m8).
    #[test]
    fn equip_and_item_refuse_under_the_costume_effect() {
        let parse = |line: &str, costume: bool| {
            parse_slash_with(
                line,
                &all_plugin_commands(),
                &test_surface(),
                &empty_entities(),
                origin(),
                None,
                None,
                Some(1),
                &[],
                kuluu_render::fishing_spot::FishingGate::Ready,
                None,
                None,
                SlashFacts {
                    costume,
                    ..Default::default()
                },
            )
        };
        for line in [
            "/equip head \"Pumpkin Head\"",
            "/equip main \"Trick Staff\"",
            "/item \"Pumpkin Pie\" <t>",
        ] {
            let SlashOutcome::Feedback(CommandFeedback::ModeLine { log_mode, text }) =
                parse(line, true)
            else {
                panic!("{line}: expected the refusal");
            };
            assert_eq!(log_mode, 123, "{line}");
            assert_eq!(
                text,
                "That command cannot be performed while wearing a costume."
            );
            assert!(
                !matches!(parse(line, false), SlashOutcome::Feedback(CommandFeedback::ModeLine { log_mode: 123, ref text }) if text.contains("costume")),
                "{line}: no refusal without the effect"
            );
        }
    }

    #[test]
    fn logout_and_shutdown_leave_only_from_the_states_that_send_them() {
        let parse = |line: &str, attack_stance: bool, own_status: u8| {
            parse_slash_with(
                line,
                &all_plugin_commands(),
                &test_surface(),
                &empty_entities(),
                origin(),
                None,
                None,
                Some(1),
                &[],
                kuluu_render::fishing_spot::FishingGate::Ready,
                None,
                None,
                SlashFacts {
                    attack_stance,
                    own_status,
                    ..Default::default()
                },
            )
        };
        for line in ["/logout", "/logout off", "/shutdown", "/shutdown on"] {
            assert!(is_silent(&parse(line, true, 0)), "{line} engaged");
            assert!(is_silent(&parse(line, false, 0x2F)), "{line} seated");
            for status in LOGOUT_STATUSES {
                assert!(!is_silent(&parse(line, false, status)), "{line} {status}");
            }
        }
    }

    /// The arming forms are refused while an event frame is up and send
    /// nothing; the `off` forms, unobserved there, still go out.
    #[test]
    fn logout_and_shutdown_are_refused_during_an_event() {
        let parse = |line: &str| {
            parse_slash_with(
                line,
                &all_plugin_commands(),
                &test_surface(),
                &empty_entities(),
                origin(),
                None,
                None,
                Some(1),
                &[],
                kuluu_render::fishing_spot::FishingGate::Ready,
                None,
                None,
                SlashFacts {
                    in_event: true,
                    ..Default::default()
                },
            )
        };
        for line in ["/logout", "/logout on", "/shutdown", "/shutdown on"] {
            let out = parse(line);
            assert!(
                matches!(
                    out,
                    SlashOutcome::Feedback(CommandFeedback::GameMessage {
                        resource: MessageResource::Errors,
                        index: error_message::NOT_AT_THIS_TIME,
                        ..
                    })
                ),
                "{line}: {out:?}"
            );
        }
        // The dispatcher checks the command class before the handler reads
        // its argument, so the off form is refused too.
        let out = parse("/logout off");
        assert!(
            matches!(
                out,
                SlashOutcome::Feedback(CommandFeedback::GameMessage {
                    resource: MessageResource::Errors,
                    index: error_message::NOT_AT_THIS_TIME,
                    ..
                })
            ),
            "/logout off: {out:?}"
        );
    }

    /// The dispatcher refuses world and action commands during an event with
    /// message 67, while chat channels still go out.
    #[test]
    fn attack_and_world_commands_are_refused_during_an_event() {
        let parse = |line: &str| {
            parse_slash_with(
                line,
                &all_plugin_commands(),
                &test_surface(),
                &empty_entities(),
                origin(),
                None,
                None,
                Some(1),
                &[],
                kuluu_render::fishing_spot::FishingGate::Ready,
                None,
                None,
                SlashFacts {
                    in_event: true,
                    ..Default::default()
                },
            )
        };
        let refused = |out: &SlashOutcome| {
            matches!(
                out,
                SlashOutcome::Feedback(CommandFeedback::GameMessage {
                    resource: MessageResource::Errors,
                    index: error_message::NOT_AT_THIS_TIME,
                    ..
                })
            )
        };
        for line in [
            "/attack",
            "/a",
            "/attackoff",
            "/logout",
            "/shutdown",
            "/sit",
            "/item Potion",
            "/targetnpc",
            "/check",
            "/help",
            "/clock",
        ] {
            let out = parse(line);
            assert!(refused(&out), "{line}: {out:?}");
        }
        assert!(matches!(
            parse("/echo hello"),
            SlashOutcome::Echo(text) if text == "hello"
        ));
        assert!(matches!(
            parse("/say hello"),
            SlashOutcome::Command(AgentCommand::Chat { kind: 0, .. })
        ));
        assert!(matches!(
            parse("/p hello"),
            SlashOutcome::Command(AgentCommand::Chat { kind: 4, .. })
        ));
    }

    /// The reference refused `/wave` while a waiting event page was up with
    /// message 67 and kept the page (docs/event-chat-over-message-observations-20261219.json).
    #[test]
    fn emotes_are_refused_during_an_event() {
        let parse = |line: &str, in_event: bool| {
            parse_slash_with(
                line,
                &all_plugin_commands(),
                &test_surface(),
                &empty_entities(),
                origin(),
                None,
                None,
                Some(1),
                &[],
                kuluu_render::fishing_spot::FishingGate::Ready,
                None,
                None,
                SlashFacts {
                    in_event,
                    ..Default::default()
                },
            )
        };
        for line in ["/wave", "/bow", "/dance"] {
            let out = parse(line, true);
            assert!(
                matches!(
                    out,
                    SlashOutcome::Feedback(CommandFeedback::GameMessage {
                        resource: MessageResource::Errors,
                        index: error_message::NOT_AT_THIS_TIME,
                        ..
                    })
                ),
                "{line}: {out:?}"
            );
            assert!(
                matches!(
                    parse(line, false),
                    SlashOutcome::Command(AgentCommand::Emote { .. })
                ),
                "{line} outside an event"
            );
        }
    }

    #[test]
    fn logout_while_fishing_is_refused_and_at_rest_arms() {
        let parse = |line: &str, fishing: bool| {
            parse_slash_with(
                line,
                &all_plugin_commands(),
                &test_surface(),
                &empty_entities(),
                origin(),
                None,
                None,
                Some(1),
                &[],
                kuluu_render::fishing_spot::FishingGate::Ready,
                None,
                None,
                SlashFacts {
                    fishing,
                    ..Default::default()
                },
            )
        };
        let refused = |out: &SlashOutcome| {
            matches!(
                out,
                SlashOutcome::Feedback(CommandFeedback::GameMessage {
                    resource: MessageResource::Errors,
                    index: error_message::NOT_AT_THIS_TIME,
                    ..
                })
            )
        };
        assert!(refused(&parse("/logout", true)));
        assert!(!refused(&parse("/logout", false)));
        assert!(matches!(parse("/logout", false), SlashOutcome::Commands(_)));
        assert!(!refused(&parse("/logout off", true)));
    }

    /// Facts come from the text-input fill path (`self_is_fishing`), not a literal flag.
    #[test]
    fn logout_is_refused_from_self_status_56_and_57() {
        for status in [56u8, 57] {
            let snapshot = kuluu_snapshot::SceneSnapshot {
                self_server_status: status,
                ..Default::default()
            };
            let out = parse_slash_with(
                "/logout",
                &all_plugin_commands(),
                &test_surface(),
                &empty_entities(),
                origin(),
                None,
                None,
                Some(1),
                &[],
                kuluu_render::fishing_spot::FishingGate::Ready,
                None,
                None,
                SlashFacts {
                    fishing: crate::view_native::text_input::self_is_fishing(&snapshot),
                    ..Default::default()
                },
            );
            assert!(
                matches!(
                    out,
                    SlashOutcome::Feedback(CommandFeedback::GameMessage {
                        resource: MessageResource::Errors,
                        index: error_message::NOT_AT_THIS_TIME,
                        ..
                    })
                ),
                "status {status}: {out:?}"
            );
        }
        assert!(!crate::view_native::text_input::self_is_fishing(
            &kuluu_snapshot::SceneSnapshot::default()
        ));
    }

    #[test]
    fn a_word_that_is_neither_on_nor_off_toggles_the_countdown() {
        for (line, kind) in [
            ("/logout please", ReqLogoutKind::LogoutToggle),
            ("/logout ON", ReqLogoutKind::LogoutToggle),
            ("/shutdown maybe", ReqLogoutKind::ShutdownToggle),
        ] {
            let SlashOutcome::Commands(sent) =
                parse_slash_t(line, &empty_entities(), origin(), None, None)
            else {
                panic!("{line}");
            };
            assert_eq!(sent[0], AgentCommand::ReqLogout { kind }, "{line}");
        }
    }

    fn parse_at_target(
        line: &str,
        target: Option<u32>,
        facts: SlashFacts<'static>,
    ) -> SlashOutcome {
        let entities = [
            crate::view_native::text_input::text_tokens::tests::named_entity(1, "Friend"),
            WireEntity {
                kind: kuluu_snapshot::EntityKind::Mob,
                ..crate::view_native::text_input::text_tokens::tests::named_entity(2, "Rabbit")
            },
        ];
        parse_slash_with(
            line,
            &all_plugin_commands(),
            &test_surface(),
            &entities,
            origin(),
            target,
            None,
            None,
            &[],
            kuluu_render::fishing_spot::FishingGate::Ready,
            None,
            None,
            facts,
        )
    }

    fn engaged() -> SlashFacts<'static> {
        SlashFacts {
            attack_stance: true,
            ..Default::default()
        }
    }

    #[test]
    fn sit_and_sitchair_are_ignored_while_engaged() {
        for line in ["/sit", "/sit on", "/sitchair", "/sitchair 1"] {
            let got = parse_at_target(line, Some(2), engaged());
            assert!(
                matches!(got, SlashOutcome::Feedback(CommandFeedback::Silent)),
                "{line}: {got:?}"
            );
        }
    }

    #[test]
    fn fish_refuses_while_resting_and_is_silent_while_engaged() {
        let resting = SlashFacts {
            healing: true,
            ..Default::default()
        };
        assert_eq!(
            match parse_at_target("/fish", None, resting) {
                SlashOutcome::Feedback(feedback) => feedback,
                other => panic!("expected a refusal, got {other:?}"),
            },
            CommandFeedback::game_message(MessageResource::Errors, error_message::WHILE_HEALING)
        );
        let got = parse_at_target("/fish", Some(2), engaged());
        assert!(
            matches!(got, SlashOutcome::Feedback(CommandFeedback::Silent)),
            "{got:?}"
        );
    }

    fn in_the_mog_house() -> SlashFacts<'static> {
        SlashFacts {
            in_mog_house: true,
            ..Default::default()
        }
    }

    fn area_refusal() -> CommandFeedback {
        CommandFeedback::game_message(MessageResource::Errors, error_message::CANNOT_USE_HERE)
    }

    #[test]
    fn bare_fish_is_silent_in_the_mog_house() {
        let got = parse_at_target("/fish", None, in_the_mog_house());
        assert!(
            matches!(got, SlashOutcome::Feedback(CommandFeedback::Silent)),
            "{got:?}"
        );
        let outside = parse_at_target("/fish", None, SlashFacts::default());
        assert!(
            matches!(outside, SlashOutcome::FishingAttempt(_)),
            "{outside:?}"
        );
    }

    #[test]
    fn map_is_refused_in_the_mog_house_and_opens_outside() {
        let got = parse_at_target("/map", None, in_the_mog_house());
        assert!(
            matches!(&got, SlashOutcome::Feedback(line) if *line == area_refusal()),
            "{got:?}"
        );
        let outside = parse_at_target("/map", None, SlashFacts::default());
        assert!(matches!(outside, SlashOutcome::OpenMap), "{outside:?}");
    }

    #[test]
    fn a_spell_with_no_target_in_the_mog_house_prints_only_the_area_refusal() {
        let got = parse_at_target("/ma \"Cure\"", None, in_the_mog_house());
        assert!(
            matches!(&got, SlashOutcome::Feedback(line) if *line == area_refusal()),
            "{got:?}"
        );
        let outside = parse_at_target("/ma \"Cure\"", None, SlashFacts::default());
        assert!(is_command_error(&outside, "/ma \"Cure\""), "{outside:?}");
    }

    #[test]
    fn bare_shoot_on_a_monster_is_a_command_error() {
        for facts in [SlashFacts::default(), engaged()] {
            let got = parse_at_target("/shoot", Some(2), facts);
            assert!(is_command_error(&got, "/shoot"), "{got:?}");
        }
    }

    const PARTY_FLAG_LINES: [&str; 6] = [
        "/invite",
        "/inv on",
        "/invite off",
        "/autogroup",
        "/ag on",
        "/autogroup off",
    ];

    /// Parses `line` as character 4 with `party`, with the entity `target`
    /// selected: 1 is another player and 2 a monster.
    fn parse_in_party(
        line: &str,
        party: &[kuluu_snapshot::PartyMember],
        target: Option<u32>,
        facts: SlashFacts<'static>,
    ) -> SlashOutcome {
        let entities = [
            ent(1, "Friend", EntityKind::Pc, 0.0, 0.0),
            ent(2, "Rabbit", EntityKind::Mob, 0.0, 0.0),
        ];
        parse_slash_with(
            line,
            &all_plugin_commands(),
            &test_surface(),
            &entities,
            origin(),
            target,
            None,
            Some(4),
            party,
            kuluu_render::fishing_spot::FishingGate::Ready,
            None,
            None,
            facts,
        )
    }

    fn for_each_party_flag_case(
        party: &[kuluu_snapshot::PartyMember],
        check: impl Fn(&str, SlashOutcome),
    ) {
        for line in PARTY_FLAG_LINES {
            for target in [None, Some(1), Some(2)] {
                for facts in [SlashFacts::default(), engaged()] {
                    check(line, parse_in_party(line, party, target, facts));
                }
            }
        }
    }

    fn switches_a_flag(line: &str, got: SlashOutcome) {
        assert!(
            matches!(
                got,
                SlashOutcome::Command(AgentCommand::SetConfigFlag { .. })
            ),
            "{line}: {got:?}"
        );
    }

    fn command_error_for(line: &str, got: SlashOutcome) {
        assert!(is_command_error(&got, line), "{line}: {got:?}");
    }

    fn leading(id: u32) -> kuluu_snapshot::PartyMember {
        kuluu_snapshot::PartyMember {
            is_party_leader: true,
            ..party_member(id, 40, 0)
        }
    }

    #[test]
    fn solo_invite_and_autogroup_switch_for_any_target_engaged_or_not() {
        for_each_party_flag_case(&[], switches_a_flag);
        for_each_party_flag_case(&[party_member(4, 40, 0)], switches_a_flag);
    }

    #[test]
    fn a_party_leader_gets_the_command_error() {
        for_each_party_flag_case(&[leading(4), party_member(5, 50, 0)], command_error_for);
        for_each_party_flag_case(&[leading(4)], command_error_for);
    }

    #[test]
    fn a_party_member_gets_the_command_error() {
        for_each_party_flag_case(&[party_member(4, 40, 0), leading(5)], command_error_for);
    }

    #[test]
    fn a_party_of_alter_egos_gets_the_authorization_refusal() {
        let party = [leading(4), party_member(0x0106_4007, 7, 0)];
        for_each_party_flag_case(&party, |line, got| {
            assert!(
                matches!(
                    got,
                    SlashOutcome::Feedback(CommandFeedback::GameMessage {
                        index: error_message::NOT_AUTHORIZED,
                        ..
                    })
                ),
                "{line}: {got:?}"
            );
        });
    }

    /// The reference refuses a bare `/shoot` with an NPC or another player
    /// selected, and prints nothing for `/invite` and `/autogroup` there
    /// (docs/command-sweep-npc-player-moghouse-paired-observations-implement-0e8f-w86-20261225.json).
    #[test]
    fn bare_shoot_on_an_npc_or_a_player_is_a_command_error() {
        let entities = [
            ent(1, "Friend", EntityKind::Pc, 0.0, 0.0),
            ent(2, "Aravoge", EntityKind::Npc, 0.0, 0.0),
        ];
        for target in [1, 2] {
            let parse =
                |line: &str| parse_slash_as(line, &entities, None, Some(target), &[], None, None);
            let got = parse("/shoot");
            assert!(is_command_error(&got, "/shoot"), "{target}: {got:?}");
            let got = parse("/invite");
            assert!(
                matches!(
                    got,
                    SlashOutcome::Command(AgentCommand::SetConfigFlag { .. })
                ),
                "{target}: {got:?}"
            );
            let got = parse("/autogroup");
            assert!(
                matches!(
                    got,
                    SlashOutcome::Command(AgentCommand::SetConfigFlag { .. })
                ),
                "{target}: {got:?}"
            );
        }
    }

    /// The reference opens Layout and the furnishing chooser from these words in
    /// the own Mog House and refuses them elsewhere
    /// (docs/command-sweep-npc-player-moghouse-paired-observations-implement-0e8f-w86-20261225.json).
    #[test]
    fn the_mog_house_words_open_their_menu_rows_in_the_own_house_only() {
        for (line, row) in [
            ("/layout", MogMenuRow::Layout),
            ("/garden", MogMenuRow::Gardening),
            ("/remodel", MogMenuRow::Remodel),
        ] {
            let inside = SlashFacts {
                own_mog_house: true,
                in_mog_house: true,
                second_floor: true,
                ..Default::default()
            };
            let got = parse_with_facts(line, &empty_entities(), inside);
            assert!(
                matches!(
                    got,
                    SlashOutcome::Command(AgentCommand::OpenMogMenuRow { row: taken }) if taken == row
                ),
                "{line}: {got:?}"
            );
            let got = parse_with_facts(line, &empty_entities(), SlashFacts::default());
            assert!(is_command_error(&got, line), "{line}: {got:?}");
        }
    }

    #[test]
    fn garden_is_refused_while_the_hold_after_a_job_choice_runs() {
        let facts = SlashFacts {
            own_mog_house: true,
            moogle_menu_held: true,
            ..Default::default()
        };
        let got = parse_with_facts("/garden", &empty_entities(), facts);
        assert!(is_command_error(&got, "/garden"), "{got:?}");
    }

    #[test]
    fn the_mog_house_words_refuse_in_the_reference_order() {
        let own = || SlashFacts {
            own_mog_house: true,
            in_mog_house: true,
            second_floor: true,
            ..Default::default()
        };
        let parse = |line: &str, facts| match parse_with_facts(line, &empty_entities(), facts) {
            SlashOutcome::Feedback(feedback) => Some(feedback),
            SlashOutcome::Command(AgentCommand::OpenMogMenuRow { .. }) => None,
            other => panic!("{line}: {other:?}"),
        };
        let errors = |index| {
            Some(CommandFeedback::game_message(
                MessageResource::Errors,
                index,
            ))
        };

        for line in ["/layout", "/remodel", "/garden"] {
            let echo = Some(line.to_string());
            let guest = SlashFacts {
                own_mog_house: false,
                costume: true,
                mog_house_open: true,
                ..own()
            };
            assert_eq!(
                parse(line, guest),
                Some(CommandFeedback::ErrorLineAndCommandError {
                    index: error_message::ANOTHER_MOG_HOUSE,
                    echo: echo.clone(),
                }),
                "{line}"
            );
            let costume = SlashFacts {
                costume: true,
                mog_house_away: true,
                mog_house_open: true,
                ..own()
            };
            assert_eq!(
                parse(line, costume),
                errors(error_message::WHILE_IN_COSTUME),
                "{line}"
            );
            let synthesis = SlashFacts {
                own_status: ffxi_proto::decode::animation::SYNTH,
                costume: true,
                ..own()
            };
            assert_eq!(
                parse(line, synthesis),
                errors(error_message::DURING_SYNTHESIS),
                "{line}"
            );
            let held = SlashFacts {
                moogle_menu_held: true,
                mog_house_away: true,
                mog_house_open: true,
                ..own()
            };
            assert_eq!(
                parse(line, held),
                Some(CommandFeedback::CommandError { echo: line.into() }),
                "{line}"
            );
            let away = SlashFacts {
                mog_house_away: true,
                mog_house_open: true,
                second_floor: false,
                ..own()
            };
            let open = SlashFacts {
                mog_house_open: true,
                ..own()
            };
            if line == "/garden" {
                assert_eq!(parse(line, away), None);
                assert_eq!(parse(line, open), None);
            } else {
                assert_eq!(
                    parse(line, away),
                    errors(error_message::MOG_HOUSE_AWAY_FROM_HOME),
                    "{line}"
                );
                assert_eq!(
                    parse(line, open),
                    Some(CommandFeedback::SoundedCommandError { echo }),
                    "{line}"
                );
            }
        }

        let one_floor = SlashFacts {
            second_floor: false,
            mog_house_open: true,
            ..own()
        };
        assert_eq!(
            parse("/remodel", one_floor),
            Some(CommandFeedback::CommandError {
                echo: "/remodel".into()
            }),
            "no sound without the second floor"
        );
    }

    #[test]
    fn the_mog_house_words_give_the_command_error_before_the_house_record() {
        for line in ["/layout", "/remodel", "/garden"] {
            let facts = SlashFacts {
                own_mog_house: true,
                in_mog_house: true,
                house_record_pending: true,
                second_floor: true,
                costume: true,
                ..Default::default()
            };
            let got = parse_with_facts(line, &empty_entities(), facts);
            assert!(is_command_error(&got, line), "{line}: {got:?}");
        }
    }

    #[test]
    fn sendpost_gives_the_command_error_before_the_house_record() {
        let facts = SlashFacts {
            house_record_pending: true,
            ..Default::default()
        };
        let got = parse_with_facts("/sendpost Name", &empty_entities(), facts);
        assert!(is_command_error(&got, "/sendpost Name"), "{got:?}");
    }

    #[test]
    fn the_mog_house_words_ignore_an_argument() {
        let own = || SlashFacts {
            own_mog_house: true,
            in_mog_house: true,
            second_floor: true,
            ..Default::default()
        };
        for (line, row) in [
            ("/layout now", MogMenuRow::Layout),
            ("/garden 1", MogMenuRow::Gardening),
            ("/remodel off", MogMenuRow::Remodel),
        ] {
            let got = parse_with_facts(line, &empty_entities(), own());
            assert!(
                matches!(
                    got,
                    SlashOutcome::Command(AgentCommand::OpenMogMenuRow { row: taken }) if taken == row
                ),
                "{line}: {got:?}"
            );
            let got = parse_with_facts(line, &empty_entities(), SlashFacts::default());
            assert!(is_command_error(&got, line), "{line}: {got:?}");
        }
    }

    #[test]
    fn layout_alone_is_refused_over_the_emote_or_mount_list() {
        let facts = || SlashFacts {
            own_mog_house: true,
            in_mog_house: true,
            second_floor: true,
            mog_house_away: true,
            emote_or_mount_list_open: true,
            ..Default::default()
        };
        let got = parse_with_facts("/layout", &empty_entities(), facts());
        assert!(is_command_error(&got, "/layout"), "{got:?}");
        let got = parse_with_facts("/garden", &empty_entities(), facts());
        assert!(
            matches!(
                got,
                SlashOutcome::Command(AgentCommand::OpenMogMenuRow { .. })
            ),
            "{got:?}"
        );
    }

    #[test]
    fn garden_does_nothing_without_the_gardening_plugin() {
        let facts = SlashFacts {
            own_mog_house: true,
            gardening_omitted: true,
            ..Default::default()
        };
        let got = parse_with_facts("/garden", &empty_entities(), facts);
        assert!(
            matches!(got, SlashOutcome::Feedback(CommandFeedback::Silent)),
            "{got:?}"
        );
    }

    #[test]
    fn sit_no_arg_toggles() {
        match parse_slash_t("/sit", &empty_entities(), origin(), None, None) {
            SlashOutcome::SetSitStance(t) => assert_eq!(t, SitToggle::Toggle),
            other => panic!("expected SetSitStance(Toggle), got {other:?}"),
        }

        let (id, ..) = expect_emote(parse_slash_t(
            "/kneel",
            &empty_entities(),
            origin(),
            None,
            None,
        ));
        assert_eq!(id, 3);
    }
    #[test]
    fn sit_treats_an_unrecognized_word_as_no_word() {
        match parse_slash_t("/sit bogus", &empty_entities(), origin(), None, None) {
            SlashOutcome::SetSitStance(t) => assert_eq!(t, SitToggle::Toggle),
            other => panic!("expected SetSitStance(Toggle), got {other:?}"),
        }
    }

    #[test]
    fn random_rolls_the_dice() {
        for (input, wanted) in [
            ("/random", 0),
            ("/random 100", 100),
            ("/random zzz", u32::MAX),
        ] {
            match parse_slash_t(input, &empty_entities(), origin(), None, None) {
                SlashOutcome::Command(AgentCommand::RollDice { number }) => {
                    assert_eq!(number, wanted, "{input}");
                }
                other => panic!("expected Command(RollDice), got {other:?}"),
            }
        }
        assert!(matches!(
            parse_slash_t("/makelinkshell2 3", &empty_entities(), origin(), None, None),
            SlashOutcome::LinkshellMake { slot: 1, number: 3 }
        ));
        assert!(matches!(
            parse_slash_t("/makelinkshell x", &empty_entities(), origin(), None, None),
            SlashOutcome::LinkshellMake { slot: 0, number: 0 }
        ));
    }

    #[test]
    fn heal_no_arg_toggles() {
        match parse_slash_t("/heal", &empty_entities(), origin(), None, None) {
            SlashOutcome::Command(AgentCommand::Heal { mode }) => {
                assert_eq!(mode, HealMode::Toggle);
            }
            other => panic!("expected Command(Heal(Toggle)), got {other:?}"),
        }
    }

    #[test]
    fn heal_on_and_off_select_explicit_modes() {
        match parse_slash_t("/heal on", &empty_entities(), origin(), None, None) {
            SlashOutcome::Command(AgentCommand::Heal { mode }) => {
                assert_eq!(mode, HealMode::On);
            }
            other => panic!("expected Command(Heal(On)), got {other:?}"),
        }
        match parse_slash_t("/heal off", &empty_entities(), origin(), None, None) {
            SlashOutcome::Command(AgentCommand::Heal { mode }) => {
                assert_eq!(mode, HealMode::Off);
            }
            other => panic!("expected Command(Heal(Off)), got {other:?}"),
        }

        match parse_slash_t("/heal toggle", &empty_entities(), origin(), None, None) {
            SlashOutcome::Command(AgentCommand::Heal { mode }) => {
                assert_eq!(mode, HealMode::Toggle);
            }
            other => panic!("expected Command(Heal(Toggle)), got {other:?}"),
        }
    }

    #[test]
    fn heal_treats_an_unrecognized_word_as_no_word() {
        for s in ["/heal please", "/heal 1", "/heal nope"] {
            assert!(
                matches!(
                    parse_slash_t(s, &empty_entities(), origin(), None, None),
                    SlashOutcome::Command(AgentCommand::Heal {
                        mode: HealMode::Toggle
                    })
                ),
                "{s}"
            );
        }
    }

    #[test]
    fn load_mmb_parses_file_id_chunk_idx_and_captures_self_pos() {
        let pos = WireVec3 {
            x: 12.5,
            y: -7.0,
            z: 3.25,
        };
        match parse_slash_t(
            "\u{002F}\u{002F}load_mmb 115 18",
            &empty_entities(),
            pos,
            None,
            None,
        ) {
            SlashOutcome::LoadMmb {
                file_id,
                chunk_idx,
                world_pos,
                entity_id,
            } => {
                assert_eq!(file_id, 115);
                assert_eq!(chunk_idx, 18);
                assert_eq!(world_pos, pos);
                assert_eq!(entity_id, None);
            }
            other => panic!("expected LoadMmb, got {other:?}"),
        }
    }

    #[test]
    fn load_mmb_on_parses_entity_id() {
        match parse_slash_t(
            "\u{002F}\u{002F}load_mmb_on 1234 115 18",
            &empty_entities(),
            origin(),
            None,
            None,
        ) {
            SlashOutcome::LoadMmb {
                file_id,
                chunk_idx,
                entity_id,
                ..
            } => {
                assert_eq!(file_id, 115);
                assert_eq!(chunk_idx, 18);
                assert_eq!(entity_id, Some(1234));
            }
            other => panic!("expected LoadMmb with entity_id, got {other:?}"),
        }

        assert!(matches!(
            parse_slash_t(
                "\u{002F}\u{002F}loadmmbon 99 7 0",
                &empty_entities(),
                origin(),
                None,
                None
            ),
            SlashOutcome::LoadMmb {
                entity_id: Some(99),
                ..
            }
        ));
        for s in [
            "//load_mmb_on",
            "//load_mmb_on 1234",
            "//load_mmb_on 1234 115",
            "//load_mmb_on foo 115 18",
        ] {
            assert!(
                matches!(
                    parse_slash_t(s, &empty_entities(), origin(), None, None),
                    SlashOutcome::Feedback(CommandFeedback::ExtensionText(_))
                ),
                "expected SystemMessage for {s}",
            );
        }
    }

    #[test]
    fn load_mmb_alias_and_bad_args() {
        assert!(matches!(
            parse_slash_t("//loadmmb 115 18", &empty_entities(), origin(), None, None),
            SlashOutcome::LoadMmb {
                file_id: 115,
                chunk_idx: 18,
                entity_id: None,
                ..
            }
        ));

        for s in [
            "//load_mmb",
            "//load_mmb 115",
            "//load_mmb foo 18",
            "//load_mmb 115 bar",
        ] {
            assert!(
                matches!(
                    parse_slash_t(s, &empty_entities(), origin(), None, None),
                    SlashOutcome::Feedback(CommandFeedback::ExtensionText(_))
                ),
                "expected SystemMessage for {s}",
            );
        }
    }

    #[test]
    fn load_mzb_parses_optional_chunk_idx() {
        let pos = WireVec3 {
            x: 1.0,
            y: 2.0,
            z: 3.0,
        };

        match parse_slash_t("//load_mzb 7368", &empty_entities(), pos, None, None) {
            SlashOutcome::LoadMzb {
                file_id,
                chunk_idx,
                world_pos,
            } => {
                assert_eq!(file_id, 7368);
                assert_eq!(chunk_idx, None);
                assert_eq!(world_pos, pos);
            }
            other => panic!("expected LoadMzb, got {other:?}"),
        }

        match parse_slash_t("//load_mzb 7368 2", &empty_entities(), pos, None, None) {
            SlashOutcome::LoadMzb {
                chunk_idx: Some(2), ..
            } => {}
            other => panic!("expected LoadMzb chunk_idx=Some(2), got {other:?}"),
        }

        assert!(matches!(
            parse_slash_t("//loadmzb 7368", &empty_entities(), pos, None, None),
            SlashOutcome::LoadMzb {
                chunk_idx: None,
                ..
            }
        ));

        for s in ["//load_mzb", "//load_mzb foo", "//load_mzb 7368 bar"] {
            assert!(
                matches!(
                    parse_slash_t(s, &empty_entities(), origin(), None, None),
                    SlashOutcome::Feedback(CommandFeedback::ExtensionText(_))
                ),
                "expected SystemMessage for {s}",
            );
        }
    }

    #[test]
    fn subarea_takes_decimal_or_hex_ids() {
        let pos = WireVec3 {
            x: 1.0,
            y: 2.0,
            z: 3.0,
        };

        match parse_slash_t("//subarea", &empty_entities(), pos, None, None) {
            SlashOutcome::SubArea {
                op: SubAreaOp::List,
                self_pos,
            } => assert_eq!(self_pos, pos),
            other => panic!("expected SubArea List, got {other:?}"),
        }

        // Both spellings name one id; no zone data is loaded.
        for s in ["//subarea 462", "//subarea 0x1CE", "//subareas 0x1ce"] {
            match parse_slash_t(s, &empty_entities(), pos, None, None) {
                SlashOutcome::SubArea {
                    op: SubAreaOp::Load(id),
                    ..
                } => assert_eq!(id, 0x1CE, "{s}"),
                other => panic!("expected SubArea Load for {s}, got {other:?}"),
            }
        }

        assert!(matches!(
            parse_slash_t("//subarea here", &empty_entities(), pos, None, None),
            SlashOutcome::SubArea {
                op: SubAreaOp::Here,
                ..
            }
        ));

        for s in ["//subarea foo", "//subarea 0xzz", "//subarea -1"] {
            assert!(
                matches!(
                    parse_slash_t(s, &empty_entities(), origin(), None, None),
                    SlashOutcome::Feedback(CommandFeedback::ExtensionText(_))
                ),
                "expected SystemMessage for {s}",
            );
        }
    }

    #[test]
    fn navmesh_no_arg_toggles() {
        match parse_slash_t("//navmesh", &empty_entities(), origin(), None, None) {
            SlashOutcome::ToggleNavmesh(None) => {}
            other => panic!("expected ToggleNavmesh(None), got {other:?}"),
        }
    }

    #[test]
    fn navmesh_on_and_off_select_explicit_modes() {
        for (cmd, expected) in [("//navmesh on", Some(true)), ("//navmesh off", Some(false))] {
            match parse_slash_t(cmd, &empty_entities(), origin(), None, None) {
                SlashOutcome::ToggleNavmesh(setting) => assert_eq!(setting, expected),
                other => panic!("expected ToggleNavmesh({expected:?}), got {other:?}"),
            }
        }
    }

    #[test]
    fn navmesh_rejects_unknown_arg() {
        for s in ["//navmesh maybe", "//navmesh 1", "//navmesh ON!"] {
            assert!(
                matches!(
                    parse_slash_t(s, &empty_entities(), origin(), None, None),
                    SlashOutcome::Feedback(CommandFeedback::ExtensionText(_))
                ),
                "expected SystemMessage for {s}"
            );
        }
    }

    #[test]
    fn pathto_numeric_three_args_dispatches() {
        match parse_slash_t(
            "//pathto 1.5 2 -3.25",
            &empty_entities(),
            origin(),
            None,
            None,
        ) {
            SlashOutcome::Command(AgentCommand::PathTo { x, y, z, .. }) => {
                assert_eq!(x, 1.5);
                assert_eq!(y, 2.0);
                assert_eq!(z, -3.25);
            }
            other => panic!("expected PathTo, got {other:?}"),
        }
    }

    #[test]
    fn pathto_target_uses_current_target_pos() {
        let mut entity = ent(42, "Bob", EntityKind::Pc, 7.0, 8.0);
        entity.pos.z = 9.0;
        match parse_slash_t("//pathto target", &[entity], origin(), Some(42), None) {
            SlashOutcome::Command(AgentCommand::PathTo { x, y, z, .. }) => {
                assert_eq!((x, y, z), (7.0, 8.0, 9.0));
            }
            other => panic!("expected PathTo from target, got {other:?}"),
        }
    }

    #[test]
    fn pathto_rejects_bad_input() {
        for s in [
            "//pathto",
            "//pathto 1 2 3 4",
            "//pathto x y z",
            "//pathto target",
        ] {
            assert!(
                matches!(
                    parse_slash_t(s, &empty_entities(), origin(), None, None),
                    SlashOutcome::Feedback(CommandFeedback::ExtensionText(_))
                ),
                "expected SystemMessage for {s}"
            );
        }
    }

    #[test]
    fn pathto_two_arg_form_uses_self_z() {
        let mut self_pos = origin();
        self_pos.z = 17.5;
        match parse_slash_t("//pathto 10 20", &empty_entities(), self_pos, None, None) {
            SlashOutcome::Command(AgentCommand::PathTo { x, y, z, .. }) => {
                assert_eq!((x, y, z), (10.0, 20.0, 17.5));
            }
            other => panic!("expected PathTo, got {other:?}"),
        }
    }

    #[test]
    fn pathto_fuzzy_name_picks_entity() {
        let entity = ent(42, "Bob", EntityKind::Pc, 7.0, 8.0);
        match parse_slash_t("//pathto bob", &[entity], origin(), None, None) {
            SlashOutcome::Command(AgentCommand::PathTo { x, y, .. }) => {
                assert_eq!((x, y), (7.0, 8.0));
            }
            other => panic!("expected PathTo, got {other:?}"),
        }
    }

    #[test]
    fn warp_numeric_three_args_emits_move() {
        match parse_slash_t(
            "\u{002F}\u{002F}warp 1.5 2 -3.25",
            &empty_entities(),
            origin(),
            None,
            None,
        ) {
            SlashOutcome::Command(AgentCommand::Move { x, y, z, heading }) => {
                assert_eq!((x, y, z), (1.5, 2.0, -3.25));

                assert_eq!(heading, 0);
            }
            other => panic!("expected Move, got {other:?}"),
        }
    }

    #[test]
    fn warp_two_arg_form_uses_self_z() {
        let mut self_pos = origin();
        self_pos.z = -42.0;
        match parse_slash_t(
            "\u{002F}\u{002F}warp 1 2",
            &empty_entities(),
            self_pos,
            None,
            None,
        ) {
            SlashOutcome::Command(AgentCommand::Move { x, y, z, .. }) => {
                assert_eq!((x, y, z), (1.0, 2.0, -42.0));
            }
            other => panic!("expected Move, got {other:?}"),
        }
    }

    #[test]
    fn warp_preserves_self_heading() {
        let self_pos = origin();
        let mut me = ent(1, "Me", EntityKind::Pc, self_pos.x, self_pos.y);
        me.pos.z = self_pos.z;
        me.heading = 64;
        match parse_slash_t(
            "\u{002F}\u{002F}warp 100 200 5",
            &[me],
            self_pos,
            None,
            None,
        ) {
            SlashOutcome::Command(AgentCommand::Move { heading, .. }) => {
                assert_eq!(heading, 64);
            }
            other => panic!("expected Move, got {other:?}"),
        }
    }

    #[test]
    fn warp_target_form_emits_move_to_target() {
        let entity = ent(42, "Mob", EntityKind::Mob, 11.0, 22.0);
        match parse_slash_t(
            "\u{002F}\u{002F}warp target",
            &[entity],
            origin(),
            Some(42),
            None,
        ) {
            SlashOutcome::Command(AgentCommand::Move { x, y, .. }) => {
                assert_eq!((x, y), (11.0, 22.0));
            }
            other => panic!("expected Move, got {other:?}"),
        }
    }

    #[test]
    fn warp_fuzzy_entity_match() {
        let entity = ent(42, "Bob", EntityKind::Pc, 7.0, 8.0);
        match parse_slash_t("\u{002F}\u{002F}warp bo", &[entity], origin(), None, None) {
            SlashOutcome::Command(AgentCommand::Move { x, y, .. }) => {
                assert_eq!((x, y), (7.0, 8.0));
            }
            other => panic!("expected Move, got {other:?}"),
        }
    }

    #[test]
    fn warp_rejects_empty_and_unmatched() {
        for s in ["\u{002F}\u{002F}warp", "\u{002F}\u{002F}warp nosuchname"] {
            assert!(
                matches!(
                    parse_slash_t(s, &empty_entities(), origin(), None, None),
                    SlashOutcome::Feedback(CommandFeedback::ExtensionText(_))
                ),
                "expected SystemMessage for {s}"
            );
        }
    }

    #[test]
    fn cancel_emits_cancel_command() {
        assert!(matches!(
            parse_slash_t(
                "\u{002F}\u{002F}cancel",
                &empty_entities(),
                origin(),
                None,
                None
            ),
            SlashOutcome::Command(AgentCommand::Cancel)
        ));
    }

    #[test]
    fn attack_uses_current_target_and_engage_goal() {
        let entities = vec![ent(42, "Mob", EntityKind::Mob, 0.0, 0.0)];
        let out = parse_slash_t("/attack", &entities, origin(), Some(42), None);
        match out {
            SlashOutcome::Command(AgentCommand::Engage { target_id }) => {
                assert_eq!(target_id, 42);
            }
            other => panic!("expected Engage, got {other:?}"),
        }
    }

    /// The survey's case: `/attack <t>` on a mob 15 yalms away did nothing.
    #[test]
    fn attack_resolves_the_current_target_token() {
        let entities = vec![ent(42, "Wild Sheep", EntityKind::Mob, 15.0, 0.0)];
        for line in ["/attack <t>", "/attack <T>"] {
            assert!(
                matches!(
                    parse_slash_t(line, &entities, origin(), Some(42), None),
                    SlashOutcome::AttackOnCurrentTarget { target_id: 42 }
                ),
                "{line}"
            );
        }
        assert!(is_silent(&parse_slash_t(
            "/attack <t>",
            &entities,
            origin(),
            None,
            None
        )));
    }

    #[test]
    fn engaged_attack_switches_the_selected_target_and_bare_attack_disengages() {
        let mut mob = ent(42, "Wild Sheep", EntityKind::Mob, 5.0, 0.0);
        mob.act_index = 17;
        for (attack_stance, battle_target) in [(true, None), (false, Some(42)), (false, Some(41))] {
            let parse = |line, current_target| {
                parse_slash_with(
                    line,
                    &all_plugin_commands(),
                    &test_surface(),
                    std::slice::from_ref(&mob),
                    origin(),
                    current_target,
                    None,
                    Some(7),
                    &[],
                    kuluu_render::fishing_spot::FishingGate::Ready,
                    battle_target,
                    None,
                    SlashFacts {
                        attack_stance,
                        ..Default::default()
                    },
                )
            };
            assert!(matches!(
                parse("/attack <STNPC>", Some(42)),
                SlashOutcome::OpenSubTarget {
                    action: kuluu_render::input_mode::SubTargetAction::TypedAttack,
                    narrow: Some(_),
                }
            ));
            assert!(matches!(
                parse("/target <STNPC>", Some(42)),
                SlashOutcome::OpenSubTarget {
                    action: kuluu_render::input_mode::SubTargetAction::TypedAttack,
                    narrow: Some(_),
                }
            ));
            assert!(matches!(
                parse("/attack <T>", Some(42)),
                SlashOutcome::Command(AgentCommand::Action {
                    target_id: 42,
                    target_index: 17,
                    kind: ActionKind::ChangeTarget,
                })
            ));
            assert!(is_silent(&parse("/attack <t>", None)));
            assert!(matches!(
                parse("/attack", None),
                SlashOutcome::Command(AgentCommand::Cancel)
            ));
        }
    }

    #[test]
    fn attack_st_holds_for_the_cursor_and_the_pick_is_attacked() {
        let mut mob = ent(42, "Wild Sheep", EntityKind::Mob, 5.0, 0.0);
        mob.act_index = 17;
        let parse = |line, current_target, attack_stance, sub_target_pick| {
            parse_slash_with(
                line,
                &all_plugin_commands(),
                &test_surface(),
                std::slice::from_ref(&mob),
                origin(),
                current_target,
                None,
                Some(7),
                &[],
                kuluu_render::fishing_spot::FishingGate::Ready,
                None,
                None,
                SlashFacts {
                    attack_stance,
                    sub_target_pick,
                    ..Default::default()
                },
            )
        };
        // With no main target the line still waits for the cursor.
        for current_target in [None, Some(42)] {
            for attack_stance in [false, true] {
                for line in ["/attack <st>", "/attack <ST>"] {
                    assert!(
                        matches!(
                            parse(line, current_target, attack_stance, None),
                            SlashOutcome::HoldForSubTarget { narrow: None }
                        ),
                        "{line}"
                    );
                }
            }
        }
        assert!(matches!(
            parse("/attack <st>", None, false, Some(42)),
            SlashOutcome::Command(AgentCommand::Engage { target_id: 42 })
        ));
        assert!(matches!(
            parse("/attack <st>", None, true, Some(42)),
            SlashOutcome::Command(AgentCommand::Action {
                target_id: 42,
                target_index: 17,
                kind: ActionKind::ChangeTarget,
            })
        ));
    }

    #[test]
    fn the_words_that_name_a_screen_are_refused_over_it() {
        use kuluu_snapshot::DeliveryBoxNo;
        let over = |delivery_box, trading| SlashFacts {
            delivery_box,
            trading,
            ..Default::default()
        };
        for (word, facts, line) in [
            ("logout", over(None, true), None),
            (
                "logout",
                over(Some(DeliveryBoxNo::Outgoing), false),
                Some(error_message::WHILE_SENDING_DELIVERY),
            ),
            (
                "shutdown",
                over(Some(DeliveryBoxNo::Incoming), false),
                Some(error_message::WHILE_CHECKING_DELIVERY),
            ),
            (
                "makelinkshell2",
                over(None, true),
                Some(error_message::WHILE_TRADING),
            ),
            ("breaklinkshell", over(None, true), None),
        ] {
            assert_eq!(screen_refusal(word, &facts), line, "{word}");
        }
    }

    #[test]
    fn attack_with_an_argument_names_a_target_that_cannot_be_attacked() {
        let npc = [ent(42, "Rumoie", EntityKind::Npc, 5.0, 0.0)];
        let parse = |line| parse_slash_t(line, &npc, origin(), Some(42), None);
        assert!(matches!(
            parse("/attack <t>"),
            SlashOutcome::Feedback(CommandFeedback::GameMessage {
                resource: MessageResource::Errors,
                index: error_message::CANNOT_ATTACK,
                ..
            })
        ));
        assert!(matches!(
            parse("/attack on"),
            SlashOutcome::AttackOnCurrentTarget { target_id: 42 }
        ));
    }

    #[test]
    fn attack_and_lockon_refuse_while_a_sub_target_is_open() {
        let mob = ent(42, "Wild Sheep", EntityKind::Mob, 5.0, 0.0);
        let parse = |line, sub_target_open| {
            parse_slash_with(
                line,
                &all_plugin_commands(),
                &test_surface(),
                std::slice::from_ref(&mob),
                origin(),
                Some(42),
                None,
                Some(7),
                &[],
                kuluu_render::fishing_spot::FishingGate::Ready,
                Some(42),
                None,
                SlashFacts {
                    attack_stance: true,
                    sub_target_open,
                    ..Default::default()
                },
            )
        };
        for line in ["/attack <t>", "/attack", "/lockon"] {
            assert!(
                matches!(
                    parse(line, true),
                    SlashOutcome::Feedback(CommandFeedback::ModeLine { log_mode: 123, ref text })
                        if text == "You cannot perform that action on the selected sub-target."
                ),
                "{line}"
            );
        }
        assert!(matches!(
            parse("/lockon", false),
            SlashOutcome::ToggleLockOn
        ));
    }

    #[test]
    fn attack_on_uses_current_target_instead_of_an_entity_named_on() {
        let entities = vec![
            ent(42, "Mob", EntityKind::Mob, 5.0, 0.0),
            ent(7, "on", EntityKind::Mob, 1.0, 0.0),
        ];
        assert!(matches!(
            parse_slash_t("/attack on", &entities, origin(), Some(42), None),
            SlashOutcome::AttackOnCurrentTarget { target_id: 42 }
        ));
        assert!(is_silent(&parse_slash_t(
            "/attack on",
            &entities,
            origin(),
            None,
            None
        )));
    }

    #[test]
    fn attack_other_arguments_keep_existing_native_name_resolution() {
        let entities = vec![
            ent(42, "Mob", EntityKind::Mob, 5.0, 0.0),
            ent(7, "on", EntityKind::Mob, 1.0, 0.0),
            ent(8, "off", EntityKind::Mob, 2.0, 0.0),
            ent(9, "toggle", EntityKind::Mob, 3.0, 0.0),
            ent(10, "on guard", EntityKind::Mob, 4.0, 0.0),
        ];
        for (input, expected) in [
            ("/attack Mob", 42),
            ("/attack On", 7),
            ("/attack ON", 7),
            ("/attack OFF", 8),
            ("/attack toggle", 9),
            ("/attack on guard", 10),
        ] {
            assert!(
                matches!(
                    parse_slash_t(input, &entities, origin(), Some(42), None),
                    SlashOutcome::Command(AgentCommand::Engage { target_id }) if target_id == expected
                ),
                "{input}"
            );
        }
    }

    #[test]
    fn attack_on_beyond_thirty_yalms_attacks_the_current_target() {
        let entities = vec![
            ent(42, "Bao Bat", EntityKind::Mob, 40.0, 0.0),
            ent(7, "on", EntityKind::Mob, 1.0, 0.0),
        ];
        assert!(matches!(
            parse_slash_t("/attack on", &entities, origin(), Some(42), None),
            SlashOutcome::AttackOnCurrentTarget { target_id: 42 }
        ));
    }

    #[test]
    fn engage_alias_matches_attack() {
        let entities = vec![ent(7, "Mob", EntityKind::Mob, 0.0, 0.0)];
        match parse_slash_t("/attack", &entities, origin(), Some(7), None) {
            SlashOutcome::Command(AgentCommand::Engage { target_id }) => {
                assert_eq!(target_id, 7);
            }
            other => panic!("expected Engage, got {other:?}"),
        }
    }

    #[test]
    fn attack_beyond_thirty_yalms_is_sent_to_the_server() {
        let entities = vec![ent(42, "Bao Bat", EntityKind::Mob, 40.0, 0.0)];
        assert!(matches!(
            parse_slash_t("/attack", &entities, origin(), Some(42), None),
            SlashOutcome::Command(AgentCommand::Engage { target_id: 42 })
        ));
    }

    #[test]
    fn attack_on_a_strangers_claim_stays_local() {
        let mut e = ent(42, "Bao Bat", EntityKind::Mob, 10.0, 0.0);
        e.claim_id = 0x0100_0002;
        let entities = vec![e];
        match parse_slash_t("/attack", &entities, origin(), Some(42), None) {
            SlashOutcome::Feedback(CommandFeedback::GameMessage {
                resource: MessageResource::Basic,
                index: command_surface::basic_message::ALREADY_CLAIMED,
                target_name: None,
                ..
            }) => {}
            other => panic!("expected the claim rejection, got {other:?}"),
        }
    }

    #[test]
    fn attack_on_own_claim_still_engages() {
        let mut e = ent(42, "Bao Bat", EntityKind::Mob, 10.0, 0.0);
        e.claim_id = 0x0100_0001;
        let entities = vec![e];
        let out = parse_slash(
            "/attack",
            &test_surface(),
            &entities,
            origin(),
            Some(42),
            None,
            Some(0x0100_0001),
            &[],
            kuluu_render::fishing_spot::FishingGate::Ready,
            None,
            None,
        );
        assert!(matches!(
            out,
            SlashOutcome::Command(AgentCommand::Engage { target_id: 42 })
        ));
    }

    #[test]
    fn attackoff_emits_attack_off_action() {
        let entities = vec![ent(9, "Mob", EntityKind::Mob, 0.0, 0.0)];
        match parse_slash_t("/attackoff", &entities, origin(), Some(9), None) {
            SlashOutcome::Command(AgentCommand::Action {
                target_id, kind, ..
            }) => {
                assert_eq!(target_id, 9);
                assert!(matches!(kind, ActionKind::AttackOff));
            }
            other => panic!("expected Action(AttackOff), got {other:?}"),
        }
    }

    #[test]
    fn check_uses_current_target_with_kind_check() {
        let entities = vec![ent(7, "Mob", EntityKind::Mob, 0.0, 0.0)];
        let out = parse_slash_t("/check", &entities, origin(), Some(7), None);
        match out {
            SlashOutcome::Command(AgentCommand::CheckTarget {
                target_id,
                target_index,
                kind,
            }) => {
                assert_eq!(target_id, 7);
                assert_eq!(target_index, 7);
                assert_eq!(kind, CheckKind::Check);
            }
            other => panic!("expected CheckTarget, got {other:?}"),
        }
    }

    #[test]
    fn checkname_and_checkparam_select_correct_kind() {
        let entities = vec![ent(7, "Mob", EntityKind::Mob, 0.0, 0.0)];
        match parse_slash_t("/checkname", &entities, origin(), Some(7), None) {
            SlashOutcome::Command(AgentCommand::CheckTarget { kind, .. }) => {
                assert_eq!(kind, CheckKind::CheckName);
            }
            other => panic!("expected CheckTarget, got {other:?}"),
        }
        match parse_slash_t("/checkparam", &entities, origin(), Some(7), None) {
            SlashOutcome::Command(AgentCommand::CheckTarget { kind, .. }) => {
                assert_eq!(kind, CheckKind::CheckParam);
            }
            other => panic!("expected CheckTarget, got {other:?}"),
        }
    }

    #[test]
    fn checkparam_reads_the_players_own_parameters_for_me() {
        let entities = vec![ent(7, "Me", EntityKind::Pc, 0.0, 0.0)];
        match parse_slash_as(
            "/checkparam <me>",
            &entities,
            None,
            Some(7),
            &[],
            None,
            None,
        ) {
            SlashOutcome::Command(AgentCommand::CheckTarget {
                target_id, kind, ..
            }) => {
                assert_eq!(target_id, 7);
                assert_eq!(kind, CheckKind::CheckParam);
            }
            other => panic!("expected CheckTarget, got {other:?}"),
        }
        let out = parse_slash_as("/check", &entities, None, Some(7), &[], None, None);
        assert!(is_command_error(&out, "/check"), "{out:?}");
    }

    #[test]
    fn checkparam_of_an_unknown_name_reads_the_players_own_parameters() {
        let entities = vec![ent(7, "Me", EntityKind::Pc, 0.0, 0.0)];
        let own = |line: &str| parse_slash_as(line, &entities, None, Some(7), &[], None, None);
        assert!(matches!(
            own("/checkparam abc"),
            SlashOutcome::Command(AgentCommand::CheckTarget {
                target_id: 7,
                kind: CheckKind::CheckParam,
                ..
            })
        ));
        assert!(is_command_error(&own("/checkname abc"), "/checkname abc"));
    }

    /// The reference prints the command error for a bare /checkparam, even
    /// with the player in the scene (kuluu-next-f6s0.83.14).
    #[test]
    fn bare_checkparam_is_a_command_error() {
        let entities = vec![ent(7, "Me", EntityKind::Pc, 0.0, 0.0)];
        let out = parse_slash_as("/checkparam", &entities, None, Some(7), &[], None, None);
        assert!(is_command_error(&out, "/checkparam"), "{out:?}");
    }

    #[test]
    fn check_without_anyone_to_check_is_a_command_error() {
        for line in ["/check", "/c", "/checkname", "/checkparam", "/check Zzzqq"] {
            let out = parse_slash_t(line, &empty_entities(), origin(), None, None);
            assert!(is_command_error(&out, line), "{line}: {out:?}");
        }
    }

    /// The reference prints nothing for these with nobody selected, and for a
    /// name that matches no actor.
    #[test]
    fn targeting_commands_without_a_target_print_nothing() {
        for line in [
            "/attack",
            "/attack Zzzqq",
            "/attackoff",
            "/assist",
            "/assist Zzzqq",
            "/target Zzzqq",
            "/targetnpc",
            "/targetbnpc",
        ] {
            let out = parse_slash_t(line, &empty_entities(), origin(), None, None);
            assert!(is_silent(&out), "{line}: {out:?}");
        }
    }

    /// `/attack off` ends the fight like the Disengage row. It ignores the
    /// target, so a target that is gone or shares the word still disengages.
    #[test]
    fn attack_off_disengages_with_or_without_a_target() {
        let entities = vec![
            ent(42, "Wild Rabbit", EntityKind::Mob, 40.0, 0.0),
            ent(8, "off", EntityKind::Mob, 2.0, 0.0),
        ];
        for (entities, current) in [
            (entities.clone(), Some(42)),
            (entities, None),
            (empty_entities(), Some(42)),
        ] {
            let out = parse_slash_t("/attack off", &entities, origin(), current, None);
            assert!(
                matches!(out, SlashOutcome::Command(AgentCommand::Cancel)),
                "{current:?}: {out:?}"
            );
        }
    }

    #[test]
    fn engage_dispatches_reactor_goal() {
        let entities = vec![ent(99, "Bee", EntityKind::Mob, 1.0, 0.0)];
        match parse_slash_t("/attack", &entities, origin(), Some(99), None) {
            SlashOutcome::Command(AgentCommand::Engage { target_id }) => {
                assert_eq!(target_id, 99);
            }
            other => panic!("expected Engage, got {other:?}"),
        }
    }

    #[test]
    fn attack_is_alias_for_engage() {
        let entities = vec![ent(99, "Bee", EntityKind::Mob, 1.0, 0.0)];
        assert!(matches!(
            parse_slash_t("/attack", &entities, origin(), Some(99), None),
            SlashOutcome::Command(AgentCommand::Engage { target_id: 99 })
        ));
    }
    #[test]
    fn raw_attack_preserves_direct_action() {
        let entities = vec![ent(7, "Mob", EntityKind::Mob, 0.0, 0.0)];
        match parse_slash_t(
            "\u{002F}\u{002F}raw attack",
            &entities,
            origin(),
            Some(7),
            None,
        ) {
            SlashOutcome::Command(AgentCommand::Action {
                kind, target_id, ..
            }) => {
                assert_eq!(target_id, 7);
                assert!(matches!(kind, ActionKind::Attack));
            }
            other => panic!("expected Action{{Attack}}, got {other:?}"),
        }
    }

    #[test]
    fn raw_attackoff_preserves_direct_action() {
        let entities = vec![ent(7, "Mob", EntityKind::Mob, 0.0, 0.0)];
        match parse_slash_t(
            "\u{002F}\u{002F}raw attackoff",
            &entities,
            origin(),
            Some(7),
            None,
        ) {
            SlashOutcome::Command(AgentCommand::Action { kind, .. }) => {
                assert!(matches!(kind, ActionKind::AttackOff));
            }
            other => panic!("expected Action{{AttackOff}}, got {other:?}"),
        }
    }

    #[test]
    fn cast_with_explicit_target_and_ground_coords() {
        match parse_slash_t(
            "/magic 257 99 7 1.0 0.0 2.0",
            &empty_entities(),
            origin(),
            None,
            None,
        ) {
            SlashOutcome::Command(AgentCommand::Action {
                target_id,
                target_index,
                kind:
                    ActionKind::CastMagic {
                        spell_id,
                        pos_x,
                        pos_y,
                        pos_z,
                    },
            }) => {
                assert_eq!(spell_id, 257);
                assert_eq!(target_id, 99);
                assert_eq!(target_index, 7);
                assert_eq!(pos_x, 1.0);
                assert_eq!(pos_y, 0.0);
                assert_eq!(pos_z, 2.0);
            }
            other => panic!("expected CastMagic, got {other:?}"),
        }
    }

    #[test]
    fn echo_prints_locally_and_sends_nothing() {
        match parse_slash_t(
            "/echo  HUD baseline line ",
            &empty_entities(),
            origin(),
            None,
            None,
        ) {
            SlashOutcome::Echo(text) => assert_eq!(text, "HUD baseline line"),
            other => panic!("expected a local echo, got {other:?}"),
        }
        assert!(matches!(
            parse_slash_t("/echo", &empty_entities(), origin(), None, None),
            SlashOutcome::Echo(ref t) if t.is_empty()
        ));
    }

    #[test]
    fn coordinate_commands_reject_non_finite_values() {
        for bad in ["NaN", "inf", "-inf", "infinity"] {
            for slot in 0..3 {
                let mut xyz = ["1", "2", "3"];
                xyz[slot] = bad;
                let [x, y, z] = xyz;
                for line in [
                    format!("//warp {x} {y} {z}"),
                    format!("//pathto {x} {y} {z}"),
                    format!("//pathtoforce {x} {y} {z}"),
                ] {
                    match parse_slash_t(&line, &empty_entities(), origin(), None, None) {
                        SlashOutcome::Feedback(CommandFeedback::ExtensionText(msg)) => {
                            assert!(msg.contains("finite"), "{line}: {msg}")
                        }
                        other => panic!("{line}: expected rejection, got {other:?}"),
                    }
                }
                let line = format!("/magic 257 99 7 {x} {y} {z}");
                let out = parse_slash_t(&line, &empty_entities(), origin(), None, None);
                assert!(is_command_error(&out, &line), "{line}: {out:?}");
            }
            match parse_slash_t(
                &format!("//warp {bad} 2"),
                &empty_entities(),
                origin(),
                None,
                None,
            ) {
                SlashOutcome::Feedback(CommandFeedback::ExtensionText(msg)) => {
                    assert!(msg.contains("finite"), "{msg}")
                }
                other => panic!("two-axis {bad}: expected rejection, got {other:?}"),
            }
        }
    }

    #[test]
    fn cast_resolves_a_raw_id_target_without_the_picker() {
        let entities = vec![ent(7, "Mob", EntityKind::Mob, 0.0, 0.0)];
        match parse_slash_t("/magic 1 7", &entities, origin(), Some(7), None) {
            SlashOutcome::Command(AgentCommand::Action {
                target_id,
                kind: ActionKind::CastMagic { spell_id, .. },
                ..
            }) => {
                assert_eq!(spell_id, 1);
                assert_eq!(target_id, 7);
            }
            other => panic!("expected CastMagic, got {other:?}"),
        }
    }

    #[test]
    fn weaponskill_basic() {
        let entities = vec![ent(7, "Mob", EntityKind::Mob, 0.0, 0.0)];
        match parse_slash_as(
            "/weaponskill 16 7",
            &entities,
            Some(7),
            None,
            &[],
            Some(7),
            None,
        ) {
            SlashOutcome::Command(AgentCommand::Action {
                kind: ActionKind::Weaponskill { skill_id },
                target_id,
                ..
            }) => {
                assert_eq!(skill_id, 16);
                assert_eq!(target_id, 7);
            }
            other => panic!("expected Weaponskill, got {other:?}"),
        }
    }

    #[test]
    fn job_ability_with_no_target_opens_the_picker() {
        // Assault (88) is enemy-targeted, so a missing target argument hands
        // the choice to the sub-target cursor instead of defaulting to zero.
        assert!(matches!(
            parse_slash_t("/jobability 88", &empty_entities(), origin(), None, None),
            SlashOutcome::OpenSubTarget { .. }
        ));
    }

    fn parse_slash_as(
        buffer: &str,
        entities: &[WireEntity],
        current_target: Option<u32>,
        self_char_id: Option<u32>,
        party: &[kuluu_snapshot::PartyMember],
        battle_target: Option<u32>,
        self_pet_targid: Option<u16>,
    ) -> SlashOutcome {
        parse_slash(
            buffer,
            &test_surface(),
            entities,
            origin(),
            current_target,
            None,
            self_char_id,
            party,
            kuluu_render::fishing_spot::FishingGate::Ready,
            battle_target,
            self_pet_targid,
        )
    }

    pub(crate) fn party_member(
        id: u32,
        act_index: u16,
        party_no: u8,
    ) -> kuluu_snapshot::PartyMember {
        kuluu_snapshot::PartyMember {
            id,
            act_index,
            name: None,
            hp: 0,
            mp: 0,
            tp: 0,
            hp_pct: 100,
            mp_pct: 100,
            zone_no: 0,
            main_job: 0,
            main_job_lv: 0,
            sub_job: 0,
            sub_job_lv: 0,
            is_party_leader: false,
            is_alliance_leader: false,
            party_no,
            is_level_sync: false,
            in_mog_house: false,
        }
    }

    fn focus_line(
        line: &str,
        party: &[kuluu_snapshot::PartyMember],
        target: Option<u32>,
        focus: Option<u32>,
    ) -> SlashOutcome {
        let entities = [
            crate::view_native::text_input::text_tokens::tests::named_entity(1, "Selfy"),
            crate::view_native::text_input::text_tokens::tests::named_entity(2, "Friend"),
            crate::view_native::text_input::text_tokens::tests::named_entity(3, "Stranger"),
        ];
        parse_slash_with(
            line,
            &all_plugin_commands(),
            &test_surface(),
            &entities,
            WireVec3::default(),
            target,
            None,
            Some(1),
            party,
            kuluu_render::fishing_spot::FishingGate::Ready,
            None,
            None,
            SlashFacts {
                focus_target: focus,
                ..Default::default()
            },
        )
    }

    /// The pieces of a `/focustarget` outcome, for comparison.
    fn focus_parts(
        out: SlashOutcome,
    ) -> (
        Option<crate::view_native::focus_target::FocusChange>,
        CommandFeedback,
    ) {
        match out {
            SlashOutcome::FocusTarget { change, feedback } => (change, feedback),
            SlashOutcome::Feedback(feedback) => (None, feedback),
            other => panic!("expected a focus outcome, got {other:?}"),
        }
    }

    fn named_member(id: u32, name: &str) -> kuluu_snapshot::PartyMember {
        kuluu_snapshot::PartyMember {
            name: Some(name.into()),
            ..party_member(id, id as u16, 0)
        }
    }

    #[test]
    fn focustarget_refuses_self_and_non_members() {
        use crate::view_native::focus_target::refused_feedback;
        let party = [named_member(1, "Selfy"), named_member(2, "Friend")];
        for line in [
            "/focustarget <me>",
            "/focustarget Stranger",
            "/focustarget Selfy",
        ] {
            let (change, feedback) = focus_parts(focus_line(line, &party, None, None));
            assert_eq!((change, feedback), (None, refused_feedback()), "{line}");
        }
        let (change, feedback) = focus_parts(focus_line("/focustarget <me>", &[], None, None));
        assert_eq!((change, feedback), (None, refused_feedback()));
    }

    #[test]
    fn focustarget_enables_by_name_target_and_toggles_off() {
        use crate::view_native::focus_target::{disabled_feedback, enabled_feedback, FocusChange};
        let party = [named_member(1, "Selfy"), named_member(2, "Friend")];
        let enabled = (
            Some(FocusChange::Set {
                id: 2,
                name: "Friend".into(),
            }),
            enabled_feedback("Friend"),
        );
        assert_eq!(
            focus_parts(focus_line("/focustarget Friend", &party, None, None)),
            enabled
        );
        assert_eq!(
            focus_parts(focus_line("/focustarget", &party, Some(2), None)),
            enabled
        );
        assert_eq!(
            focus_parts(focus_line("/focustarget", &party, Some(2), Some(2))),
            (Some(FocusChange::Clear), disabled_feedback())
        );
        assert!(matches!(
            focus_line("/focustarget", &party, None, None),
            SlashOutcome::Feedback(CommandFeedback::CommandError { .. })
        ));
    }

    #[test]
    fn focustarget_bare_without_target_is_a_command_error() {
        for party in [vec![], vec![named_member(1, "Selfy")]] {
            let got = focus_line("/focustarget", &party, None, None);
            assert!(is_command_error(&got, "/focustarget"), "{got:?}");
        }
    }

    /// With focus on, the reference disables it on a named command and keeps
    /// it on when a bare command has no target to use
    /// (docs/focustarget-search-paired-observations-20261201.json).
    #[test]
    fn focustarget_while_on_disables_and_bare_without_target_errors() {
        use crate::view_native::focus_target::disabled_feedback;
        let party = [named_member(1, "Selfy"), named_member(2, "Friend")];
        assert_eq!(
            focus_parts(focus_line("/focustarget Friend", &party, None, Some(2))),
            (
                Some(crate::view_native::focus_target::FocusChange::Clear),
                disabled_feedback()
            )
        );
        let bare = focus_line("/focustarget", &party, None, Some(2));
        assert!(is_command_error(&bare, "/focustarget"), "{bare:?}");
    }

    /// `<ft>` is the focus target as a command target token. With focus off it
    /// is a command error; with focus on `/check <ft>` checks that member.
    #[test]
    fn check_resolves_the_focus_target_token() {
        let party = [named_member(1, "Selfy"), named_member(2, "Friend")];
        let on = focus_line("/check <ft>", &party, None, Some(2));
        match on {
            SlashOutcome::Command(AgentCommand::CheckTarget {
                target_id,
                target_index,
                kind,
            }) => {
                assert_eq!((target_id, target_index), (2, 2));
                assert_eq!(kind, CheckKind::Check);
            }
            other => panic!("expected CheckTarget, got {other:?}"),
        }
        let off = focus_line("/check <ft>", &party, None, None);
        assert!(is_command_error(&off, "/check <ft>"), "{off:?}");
    }

    fn ability_action(out: SlashOutcome) -> (u32, u32, u16) {
        match out {
            SlashOutcome::Command(AgentCommand::Action {
                target_id,
                target_index,
                kind: ActionKind::JobAbility { ability_id },
            }) => (ability_id, target_id, target_index),
            other => panic!("expected JobAbility, got {other:?}"),
        }
    }

    /// The form retail macros are written in (unverified), and the one a player types.
    #[test]
    fn job_ability_takes_a_quoted_name_and_the_self_token() {
        let flee = u32::from(ffxi_vocab::ability_names::id_for("Flee").expect("Flee present"));
        let entities = vec![ent(9, "Me", EntityKind::Pc, 0.0, 0.0)];
        let (ability_id, target_id, target_index) = ability_action(parse_slash_as(
            "/ja \"Flee\" <me>",
            &entities,
            None,
            Some(9),
            &[],
            None,
            None,
        ));
        assert_eq!((ability_id, target_id), (flee, 9));
        assert_eq!(target_index, entities[0].act_index);
        assert_eq!(
            ability_action(parse_slash_as(
                "/ja Flee",
                &entities,
                None,
                Some(9),
                &[],
                None,
                None
            ))
            .0,
            flee
        );
    }

    /// A multi-word name only survives the split inside quotes.
    #[test]
    fn action_names_with_spaces_need_their_quotes() {
        let entities = vec![ent(9, "Me", EntityKind::Pc, 0.0, 0.0)];
        let strikes = u32::from(
            ffxi_vocab::ability_names::id_for("Mighty Strikes").expect("Mighty Strikes present"),
        );
        assert_eq!(
            ability_action(parse_slash_as(
                "/ja \"Mighty Strikes\"",
                &entities,
                None,
                Some(9),
                &[],
                None,
                None
            ))
            .0,
            strikes
        );
        assert!(is_command_error(
            &parse_slash_as(
                "/ja Mighty Strikes",
                &entities,
                None,
                Some(9),
                &[],
                None,
                None
            ),
            "/ja Mighty Strikes"
        ));
    }

    /// A self-only ability needs no target argument, as in retail and as the
    /// menus already dispatch it.
    /// That retail needs no target either is unverified.
    #[test]
    fn a_self_only_ability_targets_self_without_a_token() {
        let entities = vec![ent(9, "Me", EntityKind::Pc, 0.0, 0.0)];
        let flee = ffxi_vocab::ability_names::id_for("Flee").expect("Flee present");
        assert!(
            ffxi_vocab::valid_target::ability(flee).is_some_and(|f| f.is_self_only()),
            "Flee is the self-only case this test rests on"
        );
        let (_, target_id, _) = ability_action(parse_slash_as(
            "/ja Flee",
            &entities,
            None,
            Some(9),
            &[],
            None,
            None,
        ));
        assert_eq!(target_id, 9);
    }

    #[test]
    fn party_and_alliance_tokens_index_one_slot_space() {
        let party = vec![
            party_member(1, 10, 0),
            party_member(2, 20, 0),
            party_member(3, 30, 1),
            party_member(4, 40, 2),
        ];
        let cure = u32::from(ffxi_vocab::spell_names::id_for("Cure").expect("Cure present"));
        for (token, want) in [("<p1>", (2, 20)), ("<a10>", (3, 30)), ("<a20>", (4, 40))] {
            match parse_slash_as(
                &format!("/ma \"Cure\" {token}"),
                &empty_entities(),
                None,
                None,
                &party,
                None,
                None,
            ) {
                SlashOutcome::Command(AgentCommand::Action {
                    target_id,
                    target_index,
                    kind: ActionKind::CastMagic { spell_id, .. },
                }) => {
                    assert_eq!(spell_id, cure);
                    assert_eq!((target_id, target_index), want, "{token}");
                }
                other => panic!("{token}: expected CastMagic, got {other:?}"),
            }
        }
        assert!(is_command_error(
            &parse_slash_as(
                "/ma Cure <p5>",
                &empty_entities(),
                None,
                None,
                &party,
                None,
                None
            ),
            "/ma Cure <p5>"
        ));
    }

    /// The own party is `<p0>`..`<p5>` whatever its server party number, and
    /// slash targets pick the same members as the chat tokens (paired
    /// observations of 2026-12-20).
    #[test]
    fn party_slot_targets_follow_the_players_own_party_like_the_chat_tokens() {
        let named = |id: u32, name: &str, party_no: u8| kuluu_snapshot::PartyMember {
            name: Some(name.into()),
            ..party_member(id, id as u16 * 10, party_no)
        };
        // The player is in party 1; party 0 is the other alliance party.
        let party = vec![
            named(1, "OtherLead", 0),
            named(2, "OtherMate", 0),
            named(5, "Mate", 1),
            named(4, "Me", 1),
        ];
        let snapshot = kuluu_snapshot::SceneSnapshot {
            self_char_id: Some(4),
            party: party.clone(),
            ..Default::default()
        };
        let values = crate::view_native::text_input::text_tokens::TokenValues::from_scene(
            &snapshot, None, None,
        );
        let (text, _) =
            crate::view_native::text_input::text_tokens::expand("<p0> <p1> <a10> <a11>", &values);
        assert_eq!(text, "Me Mate OtherLead OtherMate");
        let cure = u32::from(ffxi_vocab::spell_names::id_for("Cure").expect("Cure present"));
        for (token, want) in [
            ("<p0>", (4, 40)),
            ("<p1>", (5, 50)),
            ("<a10>", (1, 10)),
            ("<a11>", (2, 20)),
        ] {
            match parse_slash_as(
                &format!("/ma \"Cure\" {token}"),
                &empty_entities(),
                None,
                Some(4),
                &party,
                None,
                None,
            ) {
                SlashOutcome::Command(AgentCommand::Action {
                    target_id,
                    target_index,
                    kind: ActionKind::CastMagic { spell_id, .. },
                }) => {
                    assert_eq!(spell_id, cure);
                    assert_eq!((target_id, target_index), want, "{token}");
                }
                other => panic!("{token}: expected CastMagic, got {other:?}"),
            }
        }
        // `/target` resolves the same tokens as the action commands.
        for (token, want) in [
            ("<p0>", 4),
            ("<p1>", 5),
            ("<a10>", 1),
            ("<a11>", 2),
            ("<me>", 4),
        ] {
            match parse_slash_as(
                &format!("/target {token}"),
                &empty_entities(),
                None,
                Some(4),
                &party,
                None,
                None,
            ) {
                SlashOutcome::SetTarget(Some(id)) => assert_eq!(id, want, "{token}"),
                other => panic!("{token}: expected SetTarget, got {other:?}"),
            }
        }
        assert!(is_silent(&parse_slash_as(
            "/target <p2>",
            &empty_entities(),
            None,
            Some(4),
            &party,
            None,
            None,
        )));
        // Solo, `<p0>` is the player.
        match parse_slash_as(
            "/ma \"Cure\" <p0>",
            &empty_entities(),
            None,
            Some(4),
            &[],
            None,
            None,
        ) {
            SlashOutcome::Command(AgentCommand::Action {
                target_id,
                target_index,
                kind: ActionKind::CastMagic { .. },
            }) => assert_eq!((target_id, target_index), (4, 0)),
            other => panic!("solo <p0>: expected CastMagic, got {other:?}"),
        }
    }

    /// `<st>` and its suffixed forms open retail's sub-target cursor instead of
    /// resolving a target here.
    /// Unverified: no tracked observation of retail's `<st>` forms.
    #[test]
    fn st_token_opens_the_picker_on_the_spell_mask() {
        let cure = u32::from(ffxi_vocab::spell_names::id_for("Cure").expect("Cure present"));
        let entities = vec![ent(7, "Mob", EntityKind::Mob, 0.0, 0.0)];
        match parse_slash_as("/ma Cure <st>", &entities, Some(7), None, &[], None, None) {
            SlashOutcome::OpenSubTarget { action, narrow } => {
                assert_eq!(
                    action,
                    kuluu_render::input_mode::SubTargetAction::Spell(
                        u16::try_from(cure).expect("spell id fits")
                    )
                );
                assert_eq!(narrow, None);
            }
            other => panic!("expected the sub-target picker, got {other:?}"),
        }
    }

    #[test]
    fn typed_target_and_emotes_hold_for_the_sub_target_cursor() {
        let mut npc = ent(9, "Npc", EntityKind::Npc, 3.0, 0.0);
        npc.act_index = 5;
        let entities = vec![ent(7, "Mob", EntityKind::Mob, 0.0, 0.0), npc];
        for line in ["/target <stnpc>", "/bow <stnpc>", "/bow <STNPC> motion"] {
            match parse_slash_as(line, &entities, Some(7), None, &[], None, None) {
                SlashOutcome::HoldForSubTarget {
                    narrow: Some(flags),
                } => assert_eq!(flags, STNPC_FLAGS, "{line}"),
                other => panic!("{line}: expected a held line, got {other:?}"),
            }
        }
        let picked = |line| {
            parse_slash_with(
                line,
                &all_plugin_commands(),
                &test_surface(),
                &entities,
                origin(),
                Some(7),
                None,
                None,
                &[],
                kuluu_render::fishing_spot::FishingGate::Ready,
                None,
                None,
                SlashFacts {
                    sub_target_pick: Some(9),
                    ..Default::default()
                },
            )
        };
        assert!(matches!(
            picked("/target <stnpc>"),
            SlashOutcome::SetTarget(Some(9))
        ));
        assert!(matches!(
            picked("/bow <stnpc> motion"),
            SlashOutcome::Command(AgentCommand::Emote {
                mode: ffxi_proto::map::emote::mode::MOTION,
                target_id: Some(9),
                target_index: Some(5),
                ..
            })
        ));
        assert!(matches!(
            parse_slash_as("/bow", &entities, Some(7), None, &[], None, None),
            SlashOutcome::Command(AgentCommand::Emote {
                target_id: Some(7),
                ..
            })
        ));
    }

    /// Commands that open their own picker on a sub-target token keep it. `/ws` needs a battle.
    #[test]
    fn action_commands_still_open_the_picker_on_a_sub_target_token() {
        let entities = vec![ent(7, "Mob", EntityKind::Mob, 0.0, 0.0)];
        for line in [
            "/ma Cure <stpc>",
            "/ja \"Mighty Strikes\" <stnpc>",
            "/ws \"Fast Blade\" <stnpc>",
            "/ra <stnpc>",
        ] {
            assert!(
                matches!(
                    parse_slash_as(line, &entities, Some(7), None, &[], Some(7), None),
                    SlashOutcome::OpenSubTarget { .. }
                ),
                "{line}"
            );
        }
    }

    fn parse_action_line(line: &str, facts: SlashFacts) -> SlashOutcome {
        let entities = vec![
            ent(1, "Self", EntityKind::Pc, 0.0, 0.0),
            ent(7, "Mob", EntityKind::Mob, 2.0, 0.0),
        ];
        let surface = test_surface().with_spells(test_spells());
        parse_slash_with(
            line,
            &all_plugin_commands(),
            &surface,
            &entities,
            origin(),
            Some(7),
            None,
            Some(1),
            &[],
            kuluu_render::fishing_spot::FishingGate::Ready,
            None,
            None,
            facts,
        )
    }

    /// The lines Kuluu refuses: an unknown spell, one not learned, one the job cannot
    /// cast, and an ability the player lacks or that does not exist.
    fn assert_refused_lines(target: &str, check: impl Fn(&str, SlashOutcome)) {
        let refuses_cure = |spell: u16| spell == 1;
        for (line, known) in [
            ("/ma \"Zzzqq\"", &[1][..]),
            ("/ma \"Cure\"", &[][..]),
            ("/ma \"Cure\"", &[1][..]),
            ("/ja \"Zzzqq\"", &[][..]),
            ("/ja \"Mighty Strikes\"", &[][..]),
        ] {
            let line = format!("{line} {target}");
            for pick in [None, Some(7)] {
                let facts = SlashFacts {
                    spells_known: Some(known),
                    job_refuses_spell: Some(&refuses_cure),
                    abilities: Some(AbilityFacts { job: &[], pet: &[] }),
                    sub_target_pick: pick,
                    ..Default::default()
                };
                if pick.is_none() {
                    check(&line, parse_action_line(&line, facts));
                } else if sub_target_token(target).is_some() {
                    let confirmed = parse_action_line(&line, facts);
                    assert!(is_command_error(&confirmed, &line), "{line}: {confirmed:?}");
                }
            }
        }
    }

    /// The cursor comes first and the error follows the confirm; a cancel runs
    /// nothing, so the held outcome is all that a cancelled line prints.
    #[test]
    fn a_refused_action_line_holds_for_the_sub_target_cursor() {
        assert_refused_lines("<stnpc>", |line, out| match out {
            SlashOutcome::HoldForSubTarget {
                narrow: Some(flags),
            } => assert_eq!(flags, STNPC_FLAGS, "{line}"),
            other => panic!("{line}: expected a held line, got {other:?}"),
        });
        assert_refused_lines("<st>", |line, out| {
            assert!(
                matches!(out, SlashOutcome::HoldForSubTarget { narrow: None }),
                "{line}: {out:?}"
            );
        });
    }

    #[test]
    fn a_refused_action_line_without_a_sub_target_word_errors_at_once() {
        assert_refused_lines("<me>", |line, out| {
            assert!(is_command_error(&out, line), "{line}: {out:?}");
        });
    }

    #[test]
    fn a_usable_action_line_still_opens_its_own_cursor() {
        let held = |line: &str| {
            parse_action_line(
                line,
                SlashFacts {
                    spells_known: Some(&[1]),
                    abilities: Some(AbilityFacts {
                        job: &[16],
                        pet: &[],
                    }),
                    ..Default::default()
                },
            )
        };
        assert!(matches!(
            held("/ma \"Cure\" <stnpc>"),
            SlashOutcome::OpenSubTarget {
                action: kuluu_render::input_mode::SubTargetAction::Spell(1),
                ..
            }
        ));
        assert!(matches!(
            held("/ja \"Mighty Strikes\" <stnpc>"),
            SlashOutcome::OpenSubTarget {
                action: kuluu_render::input_mode::SubTargetAction::Ability(16),
                ..
            }
        ));
    }

    /// The reference kept `/check <st>` for its cursor (kuluu-next-1yjl.30):
    /// without a pick the check holds, with one it checks the pick.
    #[test]
    fn check_with_a_sub_target_token_holds_until_the_pick() {
        let entities = vec![
            ent(7, "Mob", EntityKind::Mob, 0.0, 0.0),
            ent(9, "Npc", EntityKind::Npc, 3.0, 0.0),
        ];
        assert!(matches!(
            parse_slash_as("/check <st>", &entities, Some(7), None, &[], None, None),
            SlashOutcome::HoldForSubTarget { narrow: None }
        ));
        match parse_slash_as("/check <STPC>", &entities, None, None, &[], None, None) {
            SlashOutcome::HoldForSubTarget {
                narrow: Some(flags),
            } => {
                assert!(flags.contains(ffxi_vocab::valid_target::TargetFlags::PLAYER));
                assert!(!flags.contains(ffxi_vocab::valid_target::TargetFlags::NPC));
            }
            other => panic!("expected a held check, got {other:?}"),
        }
        let picked = parse_slash_with(
            "/check <st>",
            &all_plugin_commands(),
            &test_surface(),
            &entities,
            origin(),
            Some(7),
            None,
            None,
            &[],
            kuluu_render::fishing_spot::FishingGate::Ready,
            None,
            None,
            SlashFacts {
                sub_target_pick: Some(9),
                ..Default::default()
            },
        );
        assert!(
            matches!(
                picked,
                SlashOutcome::Command(AgentCommand::CheckTarget { target_id: 9, .. })
            ),
            "{picked:?}"
        );
    }

    #[test]
    fn check_with_the_last_sub_target_examines_it() {
        let entities = vec![ent(9, "Pugil", EntityKind::Mob, 3.0, 0.0)];
        let parse = |last_sub_target| {
            parse_slash_with(
                "/check <lastst>",
                &all_plugin_commands(),
                &test_surface(),
                &entities,
                origin(),
                None,
                None,
                None,
                &[],
                kuluu_render::fishing_spot::FishingGate::Ready,
                None,
                None,
                SlashFacts {
                    last_sub_target,
                    ..Default::default()
                },
            )
        };
        assert!(matches!(
            parse(Some(9)),
            SlashOutcome::Command(AgentCommand::CheckTarget { target_id: 9, .. })
        ));
        for outcome in [parse(None), parse(Some(10))] {
            assert!(is_command_error(&outcome, "/check <lastst>"));
        }
    }

    #[test]
    fn stpt_token_narrows_to_party() {
        let entities = vec![ent(7, "Mob", EntityKind::Mob, 0.0, 0.0)];
        match parse_slash_as("/ma Cure <stpt>", &entities, Some(7), None, &[], None, None) {
            SlashOutcome::OpenSubTarget { narrow, .. } => {
                assert_eq!(
                    narrow,
                    Some(ffxi_vocab::valid_target::TargetFlags(
                        ffxi_vocab::valid_target::TargetFlags::SELF
                            | ffxi_vocab::valid_target::TargetFlags::PLAYER_PARTY
                    ))
                );
            }
            other => panic!("expected the sub-target picker, got {other:?}"),
        }
    }

    #[test]
    fn no_target_argument_prompts_the_cursor() {
        let entities = vec![ent(7, "Mob", EntityKind::Mob, 0.0, 0.0)];
        assert!(matches!(
            parse_slash_as("/jobability 88", &entities, Some(7), None, &[], None, None),
            SlashOutcome::OpenSubTarget { .. }
        ));
        // A self-only ability typed with no target fires at the player instead.
        let strikes = u32::from(
            ffxi_vocab::ability_names::id_for("Mighty Strikes").expect("Mighty Strikes present"),
        );
        let me = ent(9, "Me", EntityKind::Pc, 0.0, 0.0);
        let (ability_id, target_id, _) = ability_action(parse_slash_as(
            "/ja \"Mighty Strikes\"",
            &[me],
            None,
            Some(9),
            &[],
            None,
            None,
        ));
        assert_eq!((ability_id, target_id), (strikes, 9));
    }

    /// The reference printed the command error for a spell typed with no
    /// target argument, self-only spells included, and sent nothing
    /// (docs/command-sweep-magic-trust-equipment-paired-observations-implement-0e8f-w78-20261225.json).
    #[test]
    fn a_spell_with_no_target_argument_is_a_command_error() {
        for (word, spell, id) in [
            ("ma", "Cure", 1),
            ("nin", "Utsusemi: Ichi", 338),
            ("song", "Valor Minuet", 394),
        ] {
            let line = format!("/{word} \"{spell}\"");
            let refused = parse_knowing(&line, Some(&[id]));
            assert!(is_command_error(&refused, &line), "{line}: {refused:?}");
            let cursor = format!("{line} <st>");
            let picker = parse_knowing(&cursor, Some(&[id]));
            assert!(
                matches!(picker, SlashOutcome::OpenSubTarget { .. }),
                "{cursor}: {picker:?}"
            );
        }
    }

    #[test]
    fn bt_resolves_the_engaged_target() {
        let entities = vec![ent(7, "Mob", EntityKind::Mob, 0.0, 0.0)];
        let dia = u32::from(ffxi_vocab::spell_names::id_for("Dia").expect("Dia present"));
        match parse_slash_as("/ma Dia <bt>", &entities, Some(7), None, &[], Some(7), None) {
            SlashOutcome::Command(AgentCommand::Action {
                target_id,
                target_index,
                kind: ActionKind::CastMagic { spell_id, .. },
            }) => {
                assert_eq!(spell_id, dia);
                assert_eq!(target_id, 7);
                assert_eq!(target_index, 7);
            }
            other => panic!("expected CastMagic, got {other:?}"),
        }
        let not_engaged = parse_slash_as("/ma Dia <bt>", &entities, Some(7), None, &[], None, None);
        assert!(
            is_command_error(&not_engaged, "/ma Dia <bt>"),
            "{not_engaged:?}"
        );
    }

    #[test]
    fn pet_resolves_the_own_pet() {
        let pet = ent(0x120, "Petite Cactuar", EntityKind::Pet, 0.0, 0.0);
        let entities = vec![pet];
        let cure = u32::from(ffxi_vocab::spell_names::id_for("Cure").expect("Cure present"));
        match parse_slash_as(
            "/ma Cure <pet>",
            &entities,
            None,
            None,
            &[],
            None,
            Some(0x120),
        ) {
            SlashOutcome::Command(AgentCommand::Action {
                target_id,
                target_index,
                kind: ActionKind::CastMagic { spell_id, .. },
            }) => {
                assert_eq!(spell_id, cure);
                assert_eq!(target_id, 0x120);
                assert_eq!(target_index, 0x120);
            }
            other => panic!("expected CastMagic, got {other:?}"),
        }
        let no_pet = parse_slash_as("/ma Cure <pet>", &entities, None, None, &[], None, None);
        assert!(is_command_error(&no_pet, "/ma Cure <pet>"), "{no_pet:?}");
    }

    /// A token Kuluu cannot answer, and a token no client has, are both lines
    /// the command cannot use. Neither may silently target something else.
    #[test]
    fn unresolved_and_unknown_target_tokens_are_command_errors() {
        let entities = vec![ent(7, "Mob", EntityKind::Mob, 0.0, 0.0)];
        for line in ["/ws \"Fast Blade\" <ht>", "/ws \"Fast Blade\" <nope>"] {
            let out = parse_slash_as(line, &entities, Some(7), None, &[], Some(7), None);
            assert!(is_command_error(&out, line), "{line}: {out:?}");
        }
    }

    /// The reference answers `/weaponskill` and `/weaponskill Zzzqq` outside
    /// battle with the same refusal from the install's error table.
    #[test]
    fn weaponskill_outside_battle_is_refused_whatever_follows() {
        let entities = vec![ent(7, "Mob", EntityKind::Mob, 0.0, 0.0)];
        for line in ["/weaponskill", "/ws Zzzqq", "/ws \"Fast Blade\" <t>"] {
            let out = parse_slash_as(line, &entities, Some(7), None, &[], None, None);
            assert!(
                matches!(
                    out,
                    SlashOutcome::Feedback(CommandFeedback::GameMessage {
                        resource: MessageResource::Errors,
                        index: error_message::ONLY_DURING_BATTLE,
                        target_name: None,
                        ..
                    })
                ),
                "{line}: {out:?}"
            );
        }
    }

    /// A server-side engage sets the player's engaged status with no battle
    /// target and no local /attack; the reference accepts /ws then.
    #[test]
    fn weaponskill_follows_the_server_engaged_status() {
        let entities = vec![ent(7, "Mob", EntityKind::Mob, 0.0, 0.0)];
        let parse = |attack_stance: bool| {
            parse_slash_with(
                "/ws \"Fast Blade\" <t>",
                &all_plugin_commands(),
                &test_surface(),
                &entities,
                origin(),
                Some(7),
                None,
                Some(1),
                &[],
                kuluu_render::fishing_spot::FishingGate::Ready,
                None,
                None,
                SlashFacts {
                    attack_stance,
                    ..Default::default()
                },
            )
        };
        assert!(matches!(
            parse(true),
            SlashOutcome::Command(AgentCommand::Action {
                kind: ActionKind::Weaponskill { .. },
                ..
            })
        ));
        assert!(matches!(
            parse(false),
            SlashOutcome::Feedback(CommandFeedback::GameMessage {
                index: error_message::ONLY_DURING_BATTLE,
                ..
            })
        ));
    }

    /// /ws takes a skill name and the current-target token. A monster-only TP
    /// move shares no name space with the command, so it reports as unknown.
    #[test]
    fn weaponskill_takes_a_name_and_the_current_target_token() {
        let entities = vec![ent(7, "Mob", EntityKind::Mob, 0.0, 0.0)];
        let fast_blade = u32::from(
            ffxi_vocab::weapon_skill_names::id_for("Fast Blade").expect("Fast Blade present"),
        );
        match parse_slash_as(
            "/ws \"Fast Blade\" <t>",
            &entities,
            Some(7),
            None,
            &[],
            Some(7),
            None,
        ) {
            SlashOutcome::Command(AgentCommand::Action {
                target_id,
                kind: ActionKind::Weaponskill { skill_id },
                ..
            }) => {
                assert_eq!(skill_id, fast_blade);
                assert_eq!(target_id, 7);
            }
            other => panic!("expected Weaponskill, got {other:?}"),
        }
        assert!(is_command_error(
            &parse_slash_as(
                "/ws \"Uppercut\" <t>",
                &entities,
                Some(7),
                None,
                &[],
                Some(7),
                None
            ),
            "/ws \"Uppercut\" <t>"
        ));
    }

    /// The ground-target triple still lands after a target given as a token
    /// rather than as the raw id/index pair.
    #[test]
    fn ground_target_coords_follow_whatever_form_the_target_took() {
        let entities = vec![ent(7, "Mob", EntityKind::Mob, 0.0, 0.0)];
        for slash in ["/ma Cure <t> 1 2 3", "/ma Cure 7 0 1 2 3"] {
            match parse_slash_as(slash, &entities, Some(7), None, &[], None, None) {
                SlashOutcome::Command(AgentCommand::Action {
                    kind:
                        ActionKind::CastMagic {
                            pos_x,
                            pos_y,
                            pos_z,
                            ..
                        },
                    ..
                }) => assert_eq!((pos_x, pos_y, pos_z), (1.0, 2.0, 3.0), "{slash}"),
                other => panic!("{slash}: expected CastMagic, got {other:?}"),
            }
        }
    }

    #[test]
    fn useitem_basic() {
        let entities = vec![ent(7, "Mob", EntityKind::Mob, 0.0, 0.0)];
        for line in ["/item 0 4 4112 7", "//useitem 0 4 4112 7"] {
            match parse_slash_t(line, &entities, origin(), Some(7), None) {
                SlashOutcome::Command(AgentCommand::UseItem {
                    container,
                    slot,
                    item_no,
                    target_id,
                    ..
                }) => {
                    assert_eq!(container, 0);
                    assert_eq!(slot, 4);
                    assert_eq!(item_no, 4112);
                    assert_eq!(target_id, 7);
                }
                other => panic!("{line}: expected UseItem, got {other:?}"),
            }
        }
        // No target argument hands the choice to the sub-target cursor.
        assert!(matches!(
            parse_slash_t("/item 0 4 4112", &empty_entities(), origin(), None, None),
            SlashOutcome::OpenSubTarget { .. }
        ));
    }

    #[test]
    fn item_slash_routes_submit_one_resolved_command() {
        let entities = vec![ent(7, "Mob", EntityKind::Mob, 0.0, 0.0)];
        let boundary = ItemSubmissionBoundary::default();
        for outcome in [
            parse_slash_t("/item 0 4 4112 7", &entities, origin(), Some(7), None),
            parse_slash_t("//useitem 0 4 4112 7", &entities, origin(), Some(7), None),
            parse_equipping("/item \"Antidote\" <me>"),
        ] {
            let SlashOutcome::Command(command @ AgentCommand::UseItem { .. }) = outcome else {
                panic!("expected resolved item command");
            };
            let (tx, mut rx) = tokio::sync::mpsc::channel(1);
            submit_action(Some(&boundary), &tx, command, |_| {}).unwrap();
            assert!(matches!(rx.try_recv(), Ok(AgentCommand::UseItem { .. })));
            assert!(rx.try_recv().is_err());
        }
    }

    #[test]
    fn named_item_self_use_resolves_the_held_slot() {
        assert!(matches!(
            parse_equipping("/item \"Antidote\" <me>"),
            SlashOutcome::Command(AgentCommand::UseItem {
                container: 0,
                slot: 6,
                item_no: 4148,
                target_id: 1,
                target_index: 1,
            })
        ));
        for line in [
            "/item \"Sickle\" <me>",
            "/item \"Antidote\" <t>",
            "/item \"Antidote\"",
            "/item \"Antidote\" <me> extra",
        ] {
            assert!(is_command_error(&parse_equipping(line), line));
        }
    }

    #[test]
    fn item_uses_the_equipped_ranged_item_on_a_monster() {
        const SOULTRAPPER: u16 = 18721;
        let mut monster = ent(2, "Forest Hare", EntityKind::Mob, 2.0, 0.0);
        monster.act_index = 121;
        let item = held(19, SOULTRAPPER);
        let slot = |container_index| kuluu_snapshot::EquippedRef {
            container: 0,
            container_index,
        };
        let parse = |equipped: &[Option<kuluu_snapshot::EquippedRef>]| {
            parse_slash_with(
                "/item \"Soultrapper\" <t>",
                &all_plugin_commands(),
                &test_surface(),
                std::slice::from_ref(&monster),
                origin(),
                Some(monster.id),
                None,
                Some(1),
                &[],
                kuluu_render::fishing_spot::FishingGate::Ready,
                None,
                None,
                SlashFacts {
                    gear: Some(GearFacts {
                        inventory: &[item],
                        equipped,
                        main_job: 5,
                        main_level: 99,
                        traits: None,
                        item_names: &|_| vec!["Soultrapper".to_owned()],
                        item_races: &|_| None,
                    }),
                    ..Default::default()
                },
            )
        };
        let used = parse(&[None, None, Some(slot(19))]);
        assert!(
            matches!(
                used,
                SlashOutcome::Command(AgentCommand::UseItem {
                    container: 0,
                    slot: 19,
                    item_no: 18721,
                    target_id: 2,
                    target_index: 121,
                })
            ),
            "{used:?}"
        );
        for equipped in [[None, None, None], [None, None, Some(slot(3))]] {
            assert!(!matches!(parse(&equipped), SlashOutcome::Command(_)));
        }
    }

    #[test]
    fn volunteer_appends_the_target_and_refuses_a_bare_command() {
        let npc = ent(2, "Lucretia", EntityKind::Npc, 2.0, 0.0);
        let text = |line: &str, target| match parse_slash_t(
            line,
            std::slice::from_ref(&npc),
            origin(),
            target,
            None,
        ) {
            SlashOutcome::Command(AgentCommand::Volunteer { text }) => Some(text),
            _ => None,
        };
        assert_eq!(
            text("/volunteer Looking for party", None).as_deref(),
            Some("Looking for party")
        );
        assert_eq!(
            text("/volunteer Need a healer", Some(2)).as_deref(),
            Some("Need a healer T1 Lucretia")
        );
        let bare = parse_slash_t("/volunteer", &[], origin(), None, None);
        assert!(is_command_error(&bare, "/volunteer"), "{bare:?}");
    }

    /// Reference trial of /item: a whole name, ASCII case-folded, in quotes
    /// when it holds a space; the closing quote ends the argument.
    #[test]
    fn named_item_accepts_the_reference_spellings() {
        for line in [
            "/item \"antidote\" <me>",
            "/item \"ANTIDOTE\" <me>",
            "/item Antidote <me>",
            "/item antidote <me>",
            "/item \"Antidote\"<me>",
            "/item \"willow FISHING rod\" <me>",
            "/item \"Willow Fish. Rod\" <me>",
        ] {
            let outcome = parse_equipping(line);
            assert!(
                matches!(outcome, SlashOutcome::Command(AgentCommand::UseItem { .. })),
                "{line}"
            );
        }
        for line in [
            "/item \"Antid\" <me>",
            "/item \"Antidote \" <me>",
            "/item willow fishing rod <me>",
            "/item \"Antidote\" extra <me>",
        ] {
            assert!(is_command_error(&parse_equipping(line), line), "{line}");
        }
    }

    #[test]
    fn named_item_offers_one_held_item_to_an_in_range_npc() {
        let mut point = ent(17_481_849, "Mining Point", EntityKind::Npc, 6.0, 0.0);
        point.act_index = 121;
        let item = kuluu_snapshot::InventoryItem {
            container: 0,
            index: 19,
            item_no: 605,
            quantity: 5,
            locked: false,
            unselectable: false,
            lock_flg: 0,
            charges_remaining: None,
            next_use_vana_ts: None,
            use_delay_end_vana_ts: None,
            ready: None,
            bazaar_price: 0,
        };
        let parse = |line: &str, actor: WireEntity, item| {
            let target_id = actor.id;
            parse_slash_with(
                line,
                &all_plugin_commands(),
                &test_surface(),
                &[actor],
                origin(),
                Some(target_id),
                None,
                Some(1),
                &[],
                kuluu_render::fishing_spot::FishingGate::Ready,
                None,
                None,
                SlashFacts {
                    gear: Some(GearFacts {
                        inventory: &[item],
                        equipped: &[],
                        main_job: 1,
                        main_level: 99,
                        traits: None,
                        item_names: &|_| vec!["Pickaxe".to_owned()],
                        item_races: &|_| None,
                    }),
                    ..Default::default()
                },
            )
        };
        let line = "/item \"Pickaxe\" <t>";
        assert!(matches!(
            parse(line, point.clone(), item),
            SlashOutcome::Command(AgentCommand::NpcTrade {
                target_id: 17_481_849,
                target_index: 121,
                offer,
            }) if offer == [(19, 1)]
        ));

        let mut far = point.clone();
        far.pos.x = 6.01;
        assert!(is_command_error(&parse(line, far, item), line));
        let mut monster = point.clone();
        monster.char_flags.monster = true;
        assert!(is_command_error(&parse(line, monster, item), line));
        let mut gone = point.clone();
        gone.status = kuluu_snapshot::status_type::DISAPPEAR;
        assert!(is_command_error(&parse(line, gone, item), line));
        let wrong_index = "/item \"Pickaxe\" 17481849 122";
        assert!(is_command_error(
            &parse(wrong_index, point.clone(), item),
            wrong_index
        ));
        assert!(is_command_error(
            &parse(
                line,
                point,
                kuluu_snapshot::InventoryItem {
                    container: 1,
                    ..item
                }
            ),
            line
        ));
    }

    #[test]
    fn item_action_plugin_claims_the_named_route_only_once() {
        let mut app = App::new();
        app.init_resource::<SlashCommandRegistry>();
        app.world_mut()
            .resource_mut::<SlashCommandRegistry>()
            .register("Combat", COMBAT_COMMANDS)
            .unwrap();
        let registry = app.world().resource::<SlashCommandRegistry>();
        assert!(!commands(registry).any(|command| command.names.contains(&"item")));
        assert!(commands(registry).any(|command| command.names.contains(&"useitem")));
        app.add_plugins(ItemActionDispatchPlugin);
        let registry = app.world().resource::<SlashCommandRegistry>();
        assert_eq!(
            commands(registry)
                .filter(|command| command.names.contains(&"item"))
                .count(),
            1
        );
    }

    #[test]
    fn endevent_aliases_dispatch_end_event() {
        for input in [
            "\u{002F}\u{002F}endevent",
            "\u{002F}\u{002F}endevt",
            "\u{002F}\u{002F}clearevent",
            "\u{002F}\u{002F}clearevt",
        ] {
            match parse_slash_t(input, &empty_entities(), origin(), None, None) {
                SlashOutcome::Command(AgentCommand::EndEvent) => {}
                other => panic!("input {input:?}: expected EndEvent, got {other:?}"),
            }
        }
    }

    #[test]
    fn endcutscene_no_arg_returns_none() {
        match parse_slash_t(
            "\u{002F}\u{002F}endcutscene",
            &empty_entities(),
            origin(),
            None,
            Some(231),
        ) {
            SlashOutcome::EndCutscene { event_num } => assert_eq!(event_num, None),
            other => panic!("expected EndCutscene{{ None }}, got {other:?}"),
        }
    }

    #[test]
    fn endcutscene_with_explicit_csid_overrides_zone_lookup() {
        match parse_slash_t(
            "\u{002F}\u{002F}endcutscene 7",
            &empty_entities(),
            origin(),
            None,
            Some(235),
        ) {
            SlashOutcome::EndCutscene { event_num } => assert_eq!(event_num, Some(7)),
            other => panic!("expected EndCutscene{{ Some(7) }}, got {other:?}"),
        }
    }

    #[test]
    fn endcutscene_bad_csid_errors() {
        match parse_slash_t(
            "\u{002F}\u{002F}endcutscene abc",
            &empty_entities(),
            origin(),
            None,
            Some(231),
        ) {
            SlashOutcome::Feedback(CommandFeedback::ExtensionText(msg)) => {
                assert!(msg.to_lowercase().contains("bad csid"))
            }
            other => panic!("expected SystemMessage, got {other:?}"),
        }
    }
    #[test]
    fn endcutscene_aliases_all_work() {
        for input in [
            "\u{002F}\u{002F}endcutscene",
            "\u{002F}\u{002F}endcs",
            "\u{002F}\u{002F}skipcutscene",
            "\u{002F}\u{002F}skipcs",
        ] {
            match parse_slash_t(input, &empty_entities(), origin(), None, Some(231)) {
                SlashOutcome::EndCutscene { event_num } => assert_eq!(event_num, None),
                other => panic!("input {input:?}: expected EndCutscene, got {other:?}"),
            }
        }
    }
    #[test]
    fn snapshot_is_direct() {
        assert!(matches!(
            parse_slash_t(
                "\u{002F}\u{002F}snapshot",
                &empty_entities(),
                origin(),
                None,
                None
            ),
            SlashOutcome::Command(AgentCommand::Snapshot)
        ));
    }

    #[test]
    fn bank_parses_threshold_and_zoneline() {
        if let SlashOutcome::Feedback(CommandFeedback::ExtensionText(_)) = parse_slash_t(
            "\u{002F}\u{002F}bankwhenfull 60 0xDEADBEEF",
            &empty_entities(),
            origin(),
            None,
            None,
        ) {}
        match parse_slash_t(
            "\u{002F}\u{002F}bankwhenfull 60 12345",
            &empty_entities(),
            origin(),
            None,
            None,
        ) {
            SlashOutcome::Command(AgentCommand::BankWhenFull {
                threshold,
                mog_house_zoneline,
            }) => {
                assert_eq!(threshold, 60);
                assert_eq!(mog_house_zoneline, 12345);
            }
            other => panic!("expected BankWhenFull, got {other:?}"),
        }
    }

    #[test]
    fn zonechange_parses_line_id() {
        match parse_slash_t(
            "\u{002F}\u{002F}zonechange 42",
            &empty_entities(),
            origin(),
            None,
            None,
        ) {
            SlashOutcome::Command(AgentCommand::RequestZoneChange { line_id }) => {
                assert_eq!(line_id, 42);
            }
            other => panic!("expected RequestZoneChange, got {other:?}"),
        }
    }
    #[test]
    fn agent_pause_resume_status_parse() {
        for (input, expected) in &[
            ("\u{002F}\u{002F}agent pause", AgentControlOp::Pause),
            ("\u{002F}\u{002F}agent resume", AgentControlOp::Resume),
            ("\u{002F}\u{002F}agent unpause", AgentControlOp::Resume),
            ("\u{002F}\u{002F}agent status", AgentControlOp::Status),
            ("\u{002F}\u{002F}agent", AgentControlOp::Status),
        ] {
            match parse_slash_t(input, &empty_entities(), origin(), None, None) {
                SlashOutcome::AgentControl(op) => assert_eq!(&op, expected, "input: {input}"),
                other => panic!("expected AgentControl for `{input}`, got {other:?}"),
            }
        }
    }

    #[test]
    fn agent_unknown_subcommand_is_system_message() {
        match parse_slash_t(
            "\u{002F}\u{002F}agent wat",
            &empty_entities(),
            origin(),
            None,
            None,
        ) {
            SlashOutcome::Feedback(CommandFeedback::ExtensionText(s)) => assert!(s.contains("wat")),
            other => panic!("expected SystemMessage, got {other:?}"),
        }
    }
    /// `/help` and `/h` send the self-directed Call for Help request and
    /// print nothing themselves; the server line or refusal is the answer.
    #[test]
    fn help_sends_call_for_help_at_self() {
        let mut me = ent(42, "Me", EntityKind::Pc, 0.0, 0.0);
        me.act_index = 7;
        let entities = vec![me, ent(1, "Hare", EntityKind::Mob, 3.0, 0.0)];
        for line in ["/help", "/h"] {
            let outcome = parse_slash(
                line,
                &test_surface(),
                &entities,
                origin(),
                Some(1),
                None,
                Some(42),
                &[],
                kuluu_render::fishing_spot::FishingGate::Ready,
                None,
                None,
            );
            assert!(
                matches!(
                    outcome,
                    SlashOutcome::Command(AgentCommand::Action {
                        target_id: 42,
                        target_index: 7,
                        kind: ActionKind::Help,
                    })
                ),
                "{line}"
            );
        }
    }

    #[test]
    fn question_mark_lists_the_install_table_in_order_in_mode_157() {
        let surface = test_surface();
        let out = parse_slash_t("/?", &empty_entities(), origin(), None, None);
        let SlashOutcome::Feedback(CommandFeedback::ModeLines { log_mode, lines }) = out else {
            panic!("expected mode lines from /?, got {out:?}");
        };
        assert_eq!(log_mode, 157);
        let want: Vec<String> = std::iter::once("/?".to_owned())
            .chain(surface.command_names().map(|n| format!("/{n}")))
            .collect();
        assert_eq!(lines, want);
        assert_eq!(&lines[..3], ["/?", "/say", "/s"]);
        assert!(lines.iter().all(|l| !l.contains(" -- ")));
    }

    #[test]
    fn question_mark_without_an_install_table_keeps_the_grouped_listing() {
        let out = parse_slash(
            "/?",
            &CommandSurface::default(),
            &empty_entities(),
            origin(),
            None,
            None,
            None,
            &[],
            kuluu_render::fishing_spot::FishingGate::Ready,
            None,
            None,
        );
        match out {
            SlashOutcome::Feedback(CommandFeedback::ExtensionText(s)) => {
                assert!(s.starts_with("=== Retail commands"), "{s}");
            }
            other => panic!("expected the grouped listing, got {other:?}"),
        }
    }

    #[test]
    fn between_them_the_two_listings_name_every_category() {
        let surface = test_surface();
        let both = format!(
            "{}\n{}",
            render_help(&surface, Surface::Retail),
            render_help(&surface, Surface::Extension)
        );
        for (category, _) in COMMANDS {
            assert!(both.contains(category), "no listing names `{category}`");
        }
    }

    #[test]
    fn help_listing_fits_in_local_toast_cap() {
        let cap = kuluu_render::snapshot::LOCAL_TOAST_CAP;
        for (which, typed) in [
            (Surface::Retail, "/?"),
            (Surface::Extension, "\u{002F}\u{002F}?"),
        ] {
            let lines = render_help(&test_surface(), which).split('\n').count();
            assert!(
                lines <= cap,
                "`{typed}` renders {lines} lines but the chat buffer retains only {cap}; \
                 the top {} lines would be evicted unreadable",
                lines.saturating_sub(cap),
            );
        }
    }

    #[test]
    fn retail_help_lists_no_extension_command_and_points_at_the_other_surface() {
        let text = render_help(&test_surface(), Surface::Retail);
        assert!(
            !text.contains(EXTENSION_PREFIX.to_string().as_str())
                || text.contains("\u{002F}\u{002F}?"),
            "the only \u{002F}\u{002F} in the retail listing is the hint"
        );
        for line in text.split('\n').filter(|l| l.starts_with("  ")) {
            assert!(
                !line.trim_start().starts_with(EXTENSION_PREFIX),
                "retail listing named an extension command: {line}"
            );
        }
        assert!(text.contains("/attack"), "retail listing names its own");
        assert!(
            text.ends_with(&format!("{EXTENSION_PREFIX}{}", EXTENSION_HELP_NAMES[0])),
            "the last line points at the extension help: {text}"
        );
    }

    #[test]
    fn extension_help_lists_no_retail_command() {
        let text = render_help(&test_surface(), Surface::Extension);
        for line in text.split('\n').filter(|l| l.starts_with("  ")) {
            assert!(
                line.trim_start().starts_with(EXTENSION_PREFIX),
                "extension listing named a retail command: {line}"
            );
        }
        assert!(text.contains("\u{002F}\u{002F}exit"));
        assert!(text.contains("\u{002F}\u{002F}minimap"));
    }

    #[test]
    fn a_disabled_set_drops_out_of_the_listing_but_help_stays() {
        let mut surface = test_surface();
        surface.enabled.set_enabled(CommandSet::Dev, false);
        let text = render_help(&surface, Surface::Extension);
        assert!(
            !text.contains("\u{002F}\u{002F}pathto"),
            "dev is off: {text}"
        );
        assert!(
            text.contains("\u{002F}\u{002F}?"),
            "help lists itself whatever is off"
        );
    }

    #[test]
    fn extension_help_answers_with_its_own_set_switched_off() {
        let mut surface = test_surface();
        surface.enabled.set_enabled(CommandSet::Core, false);
        let out = parse_slash(
            "\u{002F}\u{002F}?",
            &surface,
            &empty_entities(),
            origin(),
            None,
            None,
            None,
            &[],
            kuluu_render::fishing_spot::FishingGate::Ready,
            None,
            None,
        );
        match out {
            SlashOutcome::Feedback(CommandFeedback::ExtensionText(s)) => {
                assert!(s.starts_with("=== Kuluu commands"), "{s}")
            }
            other => panic!("\u{002F}\u{002F}? did not answer: {other:?}"),
        }
    }

    /// The doubled-slash exit quits; retail has no single-slash exit, so that
    /// form is a miss with a hint.
    /// Unverified: that retail has no single-slash exit.
    #[test]
    fn exit_is_an_extension_command_and_quits() {
        assert!(matches!(
            parse_slash_t(
                "\u{002F}\u{002F}exit",
                &empty_entities(),
                origin(),
                None,
                None
            ),
            SlashOutcome::Quit
        ));
        match parse_slash_t("/exit", &empty_entities(), origin(), None, None) {
            SlashOutcome::Feedback(CommandFeedback::ExtensionText(s)) => assert!(
                s.contains(&format!("{EXTENSION_PREFIX}exit")),
                "expected a did-you-mean: {s}"
            ),
            other => panic!("/exit answered: {other:?}"),
        }
    }

    #[test]
    fn every_registered_name_dispatches_on_its_own_surface() {
        for (_, cmds) in COMMANDS {
            for cmd in *cmds {
                for name in cmd.names {
                    let slash = format!("{}{name}", cmd.prefix());
                    let out = parse_slash_t(&slash, &empty_entities(), origin(), None, None);
                    if let SlashOutcome::Feedback(CommandFeedback::ExtensionText(ref s)) = out {
                        assert!(
                            !s.starts_with("unknown command:"),
                            "registered `{slash}` dispatched to the unknown-command fallthrough"
                        );
                    }
                }
            }
        }
    }

    /// The prefix split is the whole point: a Kuluu command must not answer on
    /// the retail slash, and a retail command must not answer on the doubled
    /// one. An emote is a retail command of its own, reached through the
    /// scraped table rather than through COMMANDS, so it is skipped. A word
    /// may name one command on each surface (magic casts as retail does while
    /// its doubled form opens the menu retail has no command for) — neither is
    /// "wrong", so those are skipped too.
    /// The claims about retail's commands here are unverified.
    #[test]
    fn a_name_answers_only_on_its_own_surface() {
        for (_, cmds) in COMMANDS {
            for cmd in *cmds {
                for name in cmd.names {
                    let wrong = if cmd.set.is_retail() {
                        format!("{EXTENSION_PREFIX}{name}")
                    } else {
                        format!("/{name}")
                    };
                    if !cmd.set.is_retail()
                        && ffxi_vocab::emote_names::id_for_command(name).is_some()
                    {
                        continue;
                    }
                    if commands(&all_plugin_commands())
                        .any(|o| o.set.is_retail() != cmd.set.is_retail() && o.names.contains(name))
                    {
                        continue;
                    }
                    match parse_slash_t(&wrong, &empty_entities(), origin(), None, None) {
                        SlashOutcome::Feedback(CommandFeedback::ExtensionText(s)) => assert!(
                            s.starts_with("unknown command:"),
                            "`{wrong}` answered on the wrong surface: {s}"
                        ),
                        other => {
                            panic!("`{wrong}` answered on the wrong surface: {other:?}")
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_moved_command_says_where_it_went() {
        match parse_slash_t("/pathto target", &empty_entities(), origin(), None, None) {
            SlashOutcome::Feedback(CommandFeedback::ExtensionText(s)) => {
                assert!(
                    s.contains("\u{002F}\u{002F}pathto"),
                    "no forwarding hint: {s}"
                );
            }
            other => panic!("expected the moved-command hint, got {other:?}"),
        }
    }

    fn parse_with_facts(line: &str, entities: &[WireEntity], facts: SlashFacts) -> SlashOutcome {
        parse_slash_with(
            line,
            &all_plugin_commands(),
            &test_surface(),
            entities,
            origin(),
            None,
            None,
            None,
            &[],
            kuluu_render::fishing_spot::FishingGate::Ready,
            None,
            None,
            facts,
        )
    }

    /// Seven words with the class words of game 30261102_0.
    fn classed_surface() -> CommandSurface {
        use ffxi_dat::main_dll::{ClientCommand, CommandTable};
        let rows = [
            ("say", 0x00c3),
            ("party", 0x00e3),
            ("jump", 0x0001),
            ("names", 0x0061),
            ("wave", 0x0144),
            ("map", 0x0051),
            ("shutdown", 0x0001),
        ];
        CommandSurface::new(CommandTable::from_entries(
            rows.iter()
                .zip(1u16..)
                .map(|(&(name, flags), id)| ClientCommand {
                    name: name.to_owned(),
                    id,
                    flags,
                })
                .collect(),
        ))
    }

    #[test]
    fn the_command_class_picks_the_refusal_of_the_players_state() {
        let surface = classed_surface();
        let normal = SlashFacts::default;
        let unconscious = SlashFacts {
            unconscious: true,
            ..normal()
        };
        let mounted = SlashFacts {
            mounted: true,
            ..normal()
        };
        let event = SlashFacts {
            in_event: true,
            ..normal()
        };
        let charmed = SlashFacts {
            charmed: true,
            ..normal()
        };
        let fishing = |own_status| SlashFacts {
            fishing: true,
            own_status,
            ..normal()
        };
        let mounted_in_event = SlashFacts {
            mounted: true,
            in_event: true,
            ..normal()
        };
        for (word, facts, entry) in [
            ("jump", normal(), None),
            ("say", unconscious, Some(error_message::WHILE_UNCONSCIOUS)),
            ("names", unconscious, Some(error_message::WHILE_UNCONSCIOUS)),
            ("wave", unconscious, Some(error_message::WHILE_UNCONSCIOUS)),
            ("wave", mounted, None),
            ("wave", event, Some(error_message::NOT_AT_THIS_TIME)),
            ("party", unconscious, None),
            ("shutdown", unconscious, None),
            ("jump", mounted, Some(error_message::WHILE_MOUNTED)),
            ("map", mounted, None),
            ("map", event, Some(error_message::NOT_AT_THIS_TIME)),
            ("say", event, None),
            ("map", charmed, Some(error_message::WHILE_CHARMED)),
            ("map", fishing(56), Some(error_message::NOT_AT_THIS_TIME)),
            ("map", fishing(6), Some(error_message::WHILE_FISHING)),
            ("map", mounted_in_event, Some(error_message::WHILE_MOUNTED)),
            ("unlisted", event, None),
        ] {
            assert_eq!(state_refusal(&surface, word, &facts), entry, "{word}");
        }
    }

    #[test]
    fn party_words_are_refused_only_when_every_other_member_is_an_alter_ego() {
        const ALTER_EGO: u32 = 0x0106_4007;
        let me = party_member(4, 40, 0);
        let alter_ego = party_member(ALTER_EGO, 7, 0);
        let player = party_member(5, 50, 0);
        let refused = Some(error_message::NOT_AUTHORIZED);
        let only_alter_egos = [me.clone(), alter_ego.clone()];
        for word in ["partycmd", "alliancecmd", "join", "decline"] {
            assert_eq!(
                alter_ego_party_refusal(word, &only_alter_egos, Some(4)),
                refused,
                "{word}"
            );
        }
        assert_eq!(
            alter_ego_party_refusal("say", &only_alter_egos, Some(4)),
            None
        );
        for party in [vec![], vec![me.clone()], vec![me, alter_ego, player]] {
            assert_eq!(alter_ego_party_refusal("join", &party, Some(4)), None);
        }
    }

    /// The Layout menu is an event frame, so the facts carry both.
    fn in_layout(line: &str) -> SlashOutcome {
        let facts = SlashFacts {
            mog_house_layout: true,
            own_mog_house: true,
            in_mog_house: true,
            in_event: true,
            ..Default::default()
        };
        parse_with_facts(line, &empty_entities(), facts)
    }

    fn refused_with(outcome: &SlashOutcome, entry: u16) -> bool {
        matches!(
            outcome,
            SlashOutcome::Feedback(CommandFeedback::GameMessage {
                resource: MessageResource::Errors,
                index,
                ..
            }) if *index == entry
        )
    }

    #[test]
    fn layout_mode_refuses_the_observed_words_with_their_lines() {
        let changing = [
            "/map",
            "/bank",
            "/layout",
            "/garden",
            "/equip range \"Chakram\"",
            "/equip main \"Chakram\"",
            "/check",
            "/checkparam <me>",
            "/target <me>",
            "/equipset 1",
            "/search all",
            "/checkname",
            "/befriend",
            "/targetpc",
            "/targetnpc",
            "/targetbnpc",
            "/targetopp",
            "/friendlist",
            "/blacklist",
            "/mutelist",
            "/keyitem",
            "/quest",
            "/mission",
            "/regionmap",
            "/besiegemap",
            "/campaignmap",
            "/displayhead",
            "/bank2",
            "/mailbox",
            "/remodel",
            "/locker",
            "/storage",
            "/wardrobe",
            "/recycle",
            "/furcc",
            "/guide",
            "/primer",
            "/colonizationmap",
            "/supportdesk",
            "/recruitlist",
            "/hidefaith",
            "/hidetrust",
            "/emotefaith",
            "/emotetrust",
            "/satchel",
            "/sack",
            "/case",
            "/wardrobe2",
            "/wardrobe3",
            "/wardrobe4",
            "/wardrobe5",
            "/wardrobe6",
            "/wardrobe7",
            "/wardrobe8",
            "/mentor",
        ];
        let here = [
            "/ma \"Cure\" <me>",
            "/magic",
            "/ja \"Convert\" <me>",
            "/jobability",
            "/item \"Apple Pie\" <me>",
            "/weaponskill",
            "/monsterskill",
            "/ninjutsu",
            "/song",
            "/pet",
            "/bstpet",
        ];
        for (lines, entry) in [
            (&changing[..], error_message::WHILE_CHANGING_LAYOUT),
            (&here[..], error_message::CANNOT_USE_HERE),
        ] {
            for line in lines {
                let got = in_layout(line);
                assert!(refused_with(&got, entry), "{line}: {got:?}");
            }
        }
        for line in [
            "/itemsearch",
            "/mount",
            "/recast",
            "/returnfaith",
            "/returntrust",
            "/shoot",
            "/follow",
            "/jobemote",
            "/translate",
            "/macro",
            "/volunteer",
            "/focustarget",
            "/seacom",
        ] {
            let got = in_layout(line);
            assert!(
                matches!(
                    &got,
                    SlashOutcome::Feedback(CommandFeedback::CommandError { echo }) if echo == line
                ),
                "{line}: {got:?}"
            );
        }
        for line in [
            "/attack",
            "/lockon",
            "/inventory",
            "/jobchange",
            "/attackoff",
            "/assist",
            "/dismount",
            "/partycmd",
            "/alliancecmd",
            "/join",
            "/decline",
            "/invite",
            "/autogroup",
            "/recruit",
            "/names",
            "/partyinfo",
            "/bell",
            "/dig",
            "/fish",
            "/sitchair",
            "/automove",
            "/partyrequestcmd",
            "/jobmasterdisp",
        ] {
            let got = in_layout(line);
            assert!(
                matches!(got, SlashOutcome::Feedback(CommandFeedback::Silent)),
                "{line}: {got:?}"
            );
        }
    }

    /// A word that runs answers as it does with no event frame up.
    #[test]
    fn layout_mode_runs_the_observed_words_through_its_event_frame() {
        let outside = SlashFacts {
            own_mog_house: true,
            in_mog_house: true,
            ..Default::default()
        };
        for line in [
            "/sit",
            "/wave",
            "/say hello",
            "/clock",
            "/servmes",
            "/ver",
            "/chatmode",
            "/playtime",
            "/random",
            "/heal",
            "/areaeffect",
            "/timestamp",
            "/statustimer",
            "/lockstyleset",
            "/lastsynth",
            "/point",
            "/bow",
            "/salute",
            "/cheer",
            "/kneel",
            "/dance",
            "/nominate",
            "/vote",
            "/jump",
            "/help",
            "/aim",
            "/laugh",
            "/cry",
            "/no",
            "/nod",
            "/goodbye",
            "/welcome",
            "/joy",
            "/clap",
            "/praise",
            "/smile",
            "/poke",
            "/slap",
            "/stagger",
            "/sigh",
            "/comfort",
            "/surprised",
            "/amazed",
            "/stare",
            "/blush",
            "/angry",
            "/disgusted",
            "/muted",
            "/doze",
            "/panic",
            "/grin",
            "/dance1",
            "/dance2",
            "/dance3",
            "/dance4",
            "/think",
            "/fume",
            "/doubt",
            "/sulk",
            "/psych",
            "/huh",
            "/shocked",
            "/hurray",
            "/toss",
            "/anonymous",
            "/autotarget",
            "/online",
            "/away",
            "/hide",
            "/ignorepet",
            "/ignorefaith",
            "/ignoretrust",
            "/layoutctrl",
            "/statusparty",
            "/groundtargetst",
            "/targetcharaeffect",
            "/seacomup",
            "/yellsw",
            "/assistjsw",
            "/assistesw",
            "/blockaid",
            "/blockhelp",
            "/battlebgm",
            "/bellsw",
            "/mutebgm",
            "/mutese",
            "/lockstyle",
            "/quarry",
            "/scout",
            "/sprint",
        ] {
            let got = in_layout(line);
            let want = parse_with_facts(line, &empty_entities(), outside);
            assert_eq!(format!("{got:?}"), format!("{want:?}"), "{line}");
        }
    }

    #[test]
    fn layout_mode_refuses_jump_while_sitting() {
        for own_status in [
            ffxi_proto::decode::animation::SIT,
            ffxi_proto::decode::animation::SITCHAIR_FIRST,
        ] {
            let facts = SlashFacts {
                mog_house_layout: true,
                own_mog_house: true,
                in_mog_house: true,
                in_event: true,
                own_status,
                ..Default::default()
            };
            let got = parse_with_facts("/jump", &empty_entities(), facts);
            assert!(
                refused_with(&got, error_message::WHILE_SITTING),
                "{own_status}: {got:?}"
            );
        }
    }

    #[test]
    fn layout_mode_names_each_word_once() {
        let mut words: Vec<&str> = LAYOUT_ANSWERS
            .iter()
            .flat_map(|(_, words)| words.iter().copied())
            .collect();
        let total = words.len();
        words.sort_unstable();
        words.dedup();
        assert_eq!(words.len(), total);
    }

    #[test]
    fn layout_mode_leaves_other_words_and_other_times_alone() {
        let got = in_layout("/logout");
        assert!(
            refused_with(&got, error_message::NOT_AT_THIS_TIME),
            "{got:?}"
        );
        let got = parse_with_facts("/clock", &empty_entities(), SlashFacts::default());
        assert!(matches!(got, SlashOutcome::ClockQuery), "{got:?}");
        let got = parse_with_facts("/attack", &empty_entities(), SlashFacts::default());
        assert!(
            !refused_with(&got, error_message::WHILE_CHANGING_LAYOUT),
            "{got:?}"
        );
    }

    #[test]
    fn jump_and_sitchair_refuse_as_observed_and_send_the_chair_number() {
        let parse = |line, facts| parse_with_facts(line, &[], facts);
        let resting = SlashFacts {
            healing: true,
            ..Default::default()
        };
        let seated = SlashFacts {
            on_chair: true,
            ..Default::default()
        };
        for (line, facts, index) in [
            ("/jump", resting, error_message::WHILE_HEALING),
            ("/sitchair", resting, error_message::WHILE_HEALING),
            ("/jump", seated, error_message::WHILE_SITTING),
        ] {
            let out = parse(line, facts);
            assert!(
                matches!(
                    out,
                    SlashOutcome::Feedback(CommandFeedback::GameMessage { index: got, .. })
                        if got == index
                ),
                "{line}: {out:?}"
            );
        }
        let status = |own_status| SlashFacts {
            own_status,
            ..Default::default()
        };
        for (facts, index) in [
            (
                status(ffxi_proto::decode::animation::DEATH),
                error_message::WHILE_UNCONSCIOUS,
            ),
            (
                status(ffxi_proto::decode::animation::SYNTH),
                error_message::DURING_SYNTHESIS,
            ),
            (
                SlashFacts {
                    mounted: true,
                    ..Default::default()
                },
                error_message::WHILE_MOUNTED,
            ),
            (
                SlashFacts {
                    fishing: true,
                    ..Default::default()
                },
                error_message::WHILE_FISHING,
            ),
            (
                SlashFacts {
                    in_event: true,
                    ..Default::default()
                },
                error_message::NOT_AT_THIS_TIME,
            ),
            (
                SlashFacts {
                    charmed: true,
                    ..Default::default()
                },
                error_message::WHILE_CHARMED,
            ),
            (
                SlashFacts {
                    costume: true,
                    ..Default::default()
                },
                error_message::WHILE_IN_COSTUME,
            ),
        ] {
            let out = parse("/jump", facts);
            assert!(
                matches!(
                    out,
                    SlashOutcome::Feedback(CommandFeedback::GameMessage { index: got, .. })
                        if got == index
                ),
                "{index}: {out:?}"
            );
        }
        assert!(matches!(
            parse("/jump zzz", SlashFacts::default()),
            SlashOutcome::Command(AgentCommand::Jump)
        ));
        for (line, chair) in [
            ("/sitchair", 0),
            ("/sitchair zzz", 0),
            ("/sitchair 99", 0),
            ("/sitchair 9", 9),
        ] {
            for facts in [SlashFacts::default(), seated] {
                let out = parse(line, facts);
                assert!(
                    matches!(
                        out,
                        SlashOutcome::Command(AgentCommand::SitChair { mode: 0, chair: got })
                            if got == chair
                    ),
                    "{line}: {out:?}"
                );
            }
        }
    }

    /// Observed with two players in view (kuluu-next-1yjl.10.1): `/targetpc`
    /// selects the nearest player ahead and ignores its argument, and prints
    /// nothing. With no player ahead it keeps the selection.
    #[test]
    fn targetpc_selects_the_nearest_player_ahead_and_ignores_its_argument() {
        let entities = vec![
            ent(5, "Near", EntityKind::Pc, 4.0, 0.0),
            ent(6, "Far", EntityKind::Pc, 18.0, 0.0),
        ];
        for line in ["/targetpc", "/targetpc Far", "/targetpc zzz"] {
            let facts = SlashFacts {
                nearest_player: Some(5),
                ..Default::default()
            };
            let out = parse_with_facts(line, &entities, facts);
            assert!(
                matches!(out, SlashOutcome::SetTarget(Some(5))),
                "{line}: {out:?}"
            );
            let none = parse_with_facts(line, &entities, SlashFacts::default());
            assert!(is_silent(&none), "{line}: {none:?}");
        }
    }

    /// With two players in view and no opposition, `/targetopp` printed
    /// nothing and kept the selection.
    #[test]
    fn targetopp_prints_nothing_and_keeps_the_selection() {
        let entities = vec![
            ent(5, "Near", EntityKind::Pc, 4.0, 0.0),
            ent(6, "Far", EntityKind::Pc, 18.0, 0.0),
        ];
        let facts = SlashFacts {
            nearest_player: Some(5),
            ..Default::default()
        };
        for line in ["/targetopp", "/targetopp Far"] {
            let out = parse_with_facts(line, &entities, facts);
            assert!(is_silent(&out), "{line}: {out:?}");
        }
    }

    /// `/target <name>` names a player only: an NPC or mob name selects
    /// nothing (kuluu-next-1yjl.49).
    #[test]
    fn target_name_selects_only_players() {
        let entities = vec![
            ent(1, "Aaveleon", EntityKind::Npc, 1.0, 1.0),
            ent(2, "Forest Hare", EntityKind::Mob, 2.0, 1.0),
            ent(3, "Aaveleona", EntityKind::Pc, 9.0, 1.0),
        ];
        for line in ["/target Forest Hare", "/ta Signpost"] {
            let out = parse_slash_t(line, &entities, origin(), Some(9), None);
            assert!(is_silent(&out), "{line}: {out:?}");
        }
        let out = parse_slash_t("/target Aaveleon", &entities, origin(), Some(9), None);
        assert!(matches!(out, SlashOutcome::SetTarget(Some(3))), "{out:?}");
        let out = parse_slash_t("/ta aaveleona", &entities, origin(), Some(9), None);
        assert!(matches!(out, SlashOutcome::SetTarget(Some(3))), "{out:?}");
    }

    /// `/automove` parses to the latch request; an argument is unobserved.
    #[test]
    fn automove_parses_to_the_latch_request() {
        let out = parse_slash_t("/automove", &empty_entities(), origin(), None, None);
        assert!(matches!(out, SlashOutcome::AutoMove), "{out:?}");
        let out = parse_slash_t("/automove x", &empty_entities(), origin(), None, None);
        assert!(
            matches!(
                out,
                SlashOutcome::Feedback(CommandFeedback::Unimplemented { .. })
            ),
            "{out:?}"
        );
    }

    /// A retail command with no handler says so when it is given something
    /// to do. A word that is no command prints nothing, as in the reference.
    /// Reference observation for the spell commands' error line only:
    /// docs/action-shorthand-observations.json.
    #[test]
    fn a_retail_command_kuluu_lacks_says_so_and_an_unknown_word_does_not() {
        match parse_slash_t("/automove zzz", &empty_entities(), origin(), None, None) {
            SlashOutcome::Feedback(CommandFeedback::Unimplemented { feature }) => {
                assert_eq!(feature, "/automove");
                let feedback = || CommandFeedback::Unimplemented {
                    feature: feature.clone(),
                };
                let mut tables = crate::view_native::command_feedback::FeedbackTables::default();
                assert!(
                    crate::view_native::command_feedback::chat_lines(feedback(), &mut tables, None)
                        .is_empty(),
                    "the player sees no status text"
                );
                assert!(
                    !kuluu_session::unimplemented::note(&feature),
                    "the diagnostics log already named the command"
                );
            }
            other => panic!("expected an unimplemented outcome, got {other:?}"),
        }
        let unknown = parse_slash_t("/blargh", &empty_entities(), origin(), None, None);
        assert!(is_silent(&unknown), "{unknown:?}");
    }

    /// Each row is one line of docs/command-sweep-20261111.json or
    /// docs/command-feedback-observations.json: a command that needs an
    /// argument or a target, sent without one.
    #[test]
    fn a_retail_command_missing_its_argument_is_a_command_error() {
        for line in [
            "/item",
            "/equip",
            "/equip zzz",
            "/magic",
            "/magic Zzzqq",
            "/magic Zzzqq <me>",
            "/jobability",
            "/jobability Zzzqq",
            "/shoot",
            "/shoot Zzzqq",
            "/shoot <t>",
            "/check",
            "/check <t>",
            "/checkname",
            "/checkparam",
            "/follow",
            "/jobemote",
            "/bell zzz",
            "/say",
            "/party",
            "/shout",
            "/linkshell",
            "/tell",
            "/tell Zzzqq",
            "/emote",
        ] {
            let out = parse_slash_t(line, &empty_entities(), origin(), None, None);
            assert!(is_command_error(&out, line), "{line}: {out:?}");
        }
    }

    /// The same sources: a command with nothing to act on that the reference
    /// answers with no line at all.
    #[test]
    fn a_retail_command_with_nothing_to_act_on_prints_nothing() {
        for line in [
            "/attack",
            "/attack on",
            "/attackoff",
            "/assist",
            "/target Zzzqq",
            "/targetnpc",
            "/targetbnpc",
            "/partycmd",
            "/pcmd",
            "/partycmd add",
            "/join zzz",
            "/decline zzz",
            "/nosuchword",
            "/me tests the list.",
            "/yl hello",
        ] {
            let out = parse_slash_t(line, &empty_entities(), origin(), None, None);
            assert!(is_silent(&out), "{line}: {out:?}");
        }
    }

    /// Retail commands whose own lines are the subject of other open work.
    /// Remove a name when its command prints only what the reference prints.
    /// What the reference prints for each is unverified until observed.
    const NATIVE_TEXT_EXEMPTIONS: &[(&str, &str)] = &[
        ("logout", "kuluu-next-vtci: logout prompt and status lines"),
        ("shutdown", "kuluu-next-vtci"),
    ];

    /// The baseline profile answers the retail set only, so a retail handler
    /// that composes its own English prints a line the reference never does.
    /// The one line allowed names a form Kuluu has not built.
    /// That the reference never prints it is unverified for unobserved commands.
    #[test]
    fn no_retail_handler_returns_text_of_its_own() {
        let registry = all_plugin_commands();
        let entities = vec![
            ent(1, "Self", EntityKind::Pc, 0.0, 0.0),
            ent(7, "Mob", EntityKind::Mob, 1.0, 0.0),
        ];
        let probes = [
            "",
            "zzz",
            "zzz qqq",
            "on",
            "off",
            "toggle",
            "<t>",
            "<me>",
            "<nope>",
            "1 2",
            "Cure",
            "Cure <t>",
            "\"Fast Blade\" <t>",
            "add",
            "war bogus",
            "c4 bogus",
            "1 2 3 4 5 6 7",
        ];
        let contexts = [(None, None), (Some(7), Some(7))];
        let mut checked = 0;
        for command in commands(&registry).filter(|c| c.set.is_retail()) {
            for name in command.names {
                if NATIVE_TEXT_EXEMPTIONS
                    .iter()
                    .any(|(exempt, _)| exempt == name)
                {
                    continue;
                }
                for probe in probes {
                    for (target, battle) in contexts {
                        let line = format!("/{name} {probe}");
                        let out = parse_slash(
                            line.trim_end(),
                            &test_surface(),
                            &entities,
                            origin(),
                            target,
                            None,
                            Some(1),
                            &[],
                            kuluu_render::fishing_spot::FishingGate::Ready,
                            battle,
                            None,
                        );
                        checked += 1;
                        if let SlashOutcome::Feedback(CommandFeedback::ExtensionText(text)) = &out {
                            panic!("`{line}` printed native text: {text}");
                        }
                    }
                }
            }
        }
        assert!(
            checked > 500,
            "the retail set was not exercised ({checked})"
        );
    }

    /// An exemption that names no retail command hides nothing and should go.
    #[test]
    fn every_native_text_exemption_names_a_retail_command() {
        let registry = all_plugin_commands();
        for (name, reason) in NATIVE_TEXT_EXEMPTIONS {
            assert!(
                commands(&registry).any(|c| c.set.is_retail() && c.names.contains(name)),
                "`/{name}` ({reason}) is not a retail command"
            );
        }
    }

    /// The reference refuses these with no argument, so Kuluu prints the
    /// same refusal before it can do what the command does.
    #[test]
    fn a_bare_retail_command_kuluu_lacks_prints_the_reference_refusal() {
        let out = parse_slash_t("/recast", &empty_entities(), origin(), None, None);
        assert!(is_command_error(&out, "/recast"), "{out:?}");
    }

    fn parse_info(line: &str, surface: &CommandSurface, facts: SlashFacts) -> SlashOutcome {
        parse_slash_with(
            line,
            &all_plugin_commands(),
            surface,
            &empty_entities(),
            origin(),
            None,
            None,
            Some(1),
            &[],
            kuluu_render::fishing_spot::FishingGate::Ready,
            None,
            None,
            facts,
        )
    }

    fn mode_line_of(out: &SlashOutcome) -> Option<(u8, &str)> {
        match out {
            SlashOutcome::Feedback(CommandFeedback::ModeLine { log_mode, text }) => {
                Some((*log_mode, text))
            }
            _ => None,
        }
    }

    /// Reference lines of docs/slash-command-november-retrial-observations.json.
    #[test]
    fn information_commands_print_the_reference_lines() {
        let surface = test_surface().with_client_version(Some("30261102_0".into()));
        let facts = SlashFacts {
            play_time_s: Some(3 * 86_400 + 5 * 3_600 + 28 * 60 + 8),
            chat_mode_prefix: Some("/say "),
            synthesis_history_empty: Some(true),
            ..Default::default()
        };
        let line = |text: &str| {
            mode_line_of(&parse_info(text, &surface, facts)).map(|(m, t)| (m, t.to_owned()))
        };
        assert_eq!(line("/ver"), Some((191, "version 30261102_0".into())));
        assert_eq!(
            line("/ver example"),
            Some((191, "version 30261102_0".into()))
        );
        let play = Some((
            139,
            "Total time played is: 3 days, 5 hours, 28 minutes and 8 seconds.".to_owned(),
        ));
        assert_eq!(line("/playtime"), play);
        assert_eq!(line("/playtime abc"), play);
        assert_eq!(line("/playlog"), play);
        let chat = Some((157, "(chatmode : /say )".to_owned()));
        assert_eq!(line("/chatmode"), chat);
        assert_eq!(line("/cm"), chat);
        assert_eq!(
            line("/lastsynth"),
            Some((
                123,
                "You cannot perform this action because no synthesis history exists.".into()
            ))
        );
        for word in ["/servmes", "/smes"] {
            assert!(
                matches!(
                    parse_info(word, &surface, facts),
                    SlashOutcome::Command(AgentCommand::RequestServerMessage)
                ),
                "{word}"
            );
        }
    }

    /// A missing provider prints the command error, not a line of Kuluu's own.
    #[test]
    fn information_commands_without_a_provider_print_the_command_error() {
        let surface = test_surface();
        for word in ["/ver", "/playtime", "/chatmode", "/lastsynth"] {
            let out = parse_info(word, &surface, SlashFacts::default());
            assert!(is_command_error(&out, word), "{word}: {out:?}");
        }
    }

    /// The observed Berserk cooldown printed `[Berserk] 4:37` in
    /// mode 121.
    #[test]
    fn recast_prints_the_remaining_time_of_a_cooling_ability() {
        use crate::view_native::command_surface::PetCommandEntry;
        let berserk = ffxi_vocab::ability_names::id_for("Berserk").expect("Berserk");
        let group = ffxi_vocab::recast::ability_recast_id(berserk).expect("recast group");
        let surface =
            test_surface().with_pet_commands(PetCommandVocabulary::new(vec![PetCommandEntry {
                ordinal: 512 + berserk,
                kind: 1,
                name: "Berserk".into(),
            }]));
        let timers = [(group, 1_000 + 277)];
        let job = [berserk];
        let facts = SlashFacts {
            abilities: Some(AbilityFacts {
                job: &job,
                pet: &[],
            }),
            recasts: Some(RecastFacts {
                timers: &timers,
                now: 1_000,
            }),
            ..Default::default()
        };
        for (line, want) in [
            ("/recast Berserk", "[Berserk] 4:37"),
            ("/recast \"berserk\"", "[berserk] 4:37"),
        ] {
            let out = parse_info(line, &surface, facts);
            assert_eq!(mode_line_of(&out), Some((121, want)), "{line}");
        }
        let ready = SlashFacts {
            recasts: Some(RecastFacts {
                timers: &timers,
                now: 2_000,
            }),
            ..facts
        };
        let out = parse_info("/recast berserk", &surface, ready);
        assert_eq!(mode_line_of(&out), Some((121, "[berserk] 0:00")));
        for line in ["/recast", "/recast abc", "/recast magic"] {
            let out = parse_info(line, &surface, facts);
            assert!(is_command_error(&out, line), "{line}: {out:?}");
        }
    }

    fn recast_line(surface: &CommandSurface, facts: SlashFacts, line: &str) -> Option<String> {
        mode_line_of(&parse_info(line, surface, facts)).map(|(mode, text)| {
            assert_eq!(mode, 121, "{line}");
            text.to_owned()
        })
    }

    /// The spell branches of docs/recast-command-static-read-20261230.json
    /// (`f_1007bc10`, `f_1022ca40`, `f_1022c900`, `f_101ca990`).
    #[test]
    fn recast_reads_a_spell_the_player_can_cast() {
        let surface = test_surface().with_spells(test_spells());
        let known = [338];
        let refuses = |id: u16| id == 394;
        let next = |_: u16| Some(0);
        let ready = SlashFacts {
            spells_known: Some(&known),
            job_refuses_spell: Some(&refuses),
            spell_recast_next: Some(&next),
            ..Default::default()
        };
        assert_eq!(
            recast_line(&surface, ready, "/recast \"utsusemi: ichi\"").as_deref(),
            Some("[utsusemi: ichi] 0:00")
        );
        for (secs, time) in [(27, "0:27"), (3599, "59:59"), (3600, "1:00:00")] {
            let next = move |_: u16| Some(secs);
            let facts = SlashFacts {
                spell_recast_next: Some(&next),
                ..ready
            };
            assert_eq!(
                recast_line(&surface, facts, "/recast \"Utsusemi: Ichi\"").unwrap(),
                format!("[Utsusemi: Ichi] {time}")
            );
        }
        // Not learned, then refused for the job.
        assert_eq!(
            recast_line(&surface, ready, "/recast Cure").as_deref(),
            Some("[Cure] --:--")
        );
        let song = SlashFacts {
            spells_known: Some(&[394]),
            ..ready
        };
        assert_eq!(
            recast_line(&surface, song, "/recast \"Valor Minuet\"").as_deref(),
            Some("[Valor Minuet] --:--")
        );
        for line in [
            "/recast \"Utsusemi Ichi\"",
            "/recast 338",
            "/recast Nosuchname",
            "/recast \"Blade: Ten\"",
        ] {
            let out = parse_info(line, &surface, ready);
            assert!(is_command_error(&out, line), "{line}: {out:?}");
        }
    }

    /// The ability branches of the same record (`f_10224430`, `f_102242a0`,
    /// `f_10226730`, `f_10226830`).
    #[test]
    fn recast_reads_abilities_held_charged_and_not_held() {
        use crate::view_native::command_surface::PetCommandEntry;
        let entry = |id: u16, kind, name: &str| PetCommandEntry {
            ordinal: 512 + id,
            kind,
            name: name.into(),
        };
        // Quick Draw (124) groups kind 9, which Fire Shot (125) is.
        let surface = test_surface().with_pet_commands(
            PetCommandVocabulary::new(vec![
                entry(31, 1, "Berserk"),
                entry(35, 1, "Provoke"),
                entry(124, 1, "Quick Draw"),
                entry(125, 9, "Fire Shot"),
                entry(527, 6, "Altana's Favor"),
            ])
            .with_member_kinds([(512 + 124, 9)].into()),
        );
        let job = [31, 124, 125];
        let state = |_: u16| {
            Some(ChargeState {
                charges: 1,
                next_secs: 42,
            })
        };
        let facts = SlashFacts {
            abilities: Some(AbilityFacts {
                job: &job,
                pet: &[15],
            }),
            ability_charges: Some(&state),
            ..Default::default()
        };
        for (line, want) in [
            ("/recast BERSERK", "[BERSERK] 0:00"),
            ("/recast Berserk extra", "[Berserk] 0:00"),
            ("/recast Provoke", "[Provoke] --:--"),
            ("/recast \"Altana's Favor\"", "[Altana's Favor] 0:00"),
            ("/recast \"Fire Shot\"", "[Fire Shot] 0:42 (1)"),
            ("/recast \"Quick Draw\"", "[Quick Draw] 0:42 (1)"),
        ] {
            assert_eq!(
                recast_line(&surface, facts, line).as_deref(),
                Some(want),
                "{line}"
            );
        }
        let none = |_: u16| None;
        let without_charges = SlashFacts {
            ability_charges: Some(&none),
            ..facts
        };
        assert_eq!(
            recast_line(&surface, without_charges, "/recast \"Fire Shot\"").as_deref(),
            Some("[Fire Shot] 0:00 (0)")
        );
    }

    #[test]
    fn action_commands_are_refused_while_resting_whatever_their_arguments() {
        let surface = test_surface();
        let resting = SlashFacts {
            healing: true,
            ..Default::default()
        };
        for line in [
            "/item",
            "/magic",
            "/ma",
            "/weaponskill",
            "/ws",
            "/monsterskill",
            "/ninjutsu",
            "/song",
            "/jobability",
            "/ja",
            "/pet",
            "/bstpet",
            "/item \"Potion\" <me>",
            "/magic \"Cure\" <me>",
            "/magic \"Cure\" <st>",
            "/jobability \"Convert\" <me>",
            "/weaponskill \"Fast Blade\"",
            "/weaponskill \"Fast Blade\" <t>",
            "/weaponskill \"Fast Blade\" <me>",
            "/pet \"Fight\" <t>",
            "/pet \"Fight\" <me>",
            "/monsterskill Zzzqq",
            "/ninjutsu Zzzqq",
            "/song Zzzqq",
            "/bstpet 1 <me>",
        ] {
            let out = parse_info(line, &surface, resting);
            assert!(
                matches!(
                    out,
                    SlashOutcome::Feedback(CommandFeedback::GameMessage {
                        index: error_message::WHILE_HEALING,
                        ..
                    })
                ),
                "{line}: {out:?}"
            );
        }
    }

    #[test]
    fn bare_trust_dismissal_is_silent_while_engaged() {
        let surface = test_surface();
        let engaged = SlashFacts {
            attack_stance: true,
            ..Default::default()
        };
        for word in ["/returnfaith", "/returntrust"] {
            let out = parse_info(word, &surface, engaged);
            assert!(
                matches!(out, SlashOutcome::Feedback(CommandFeedback::Silent)),
                "{word}: {out:?}"
            );
            let standing = parse_info(word, &surface, SlashFacts::default());
            assert!(is_command_error(&standing, word), "{word}: {standing:?}");
        }
    }

    #[test]
    fn check_with_an_unmatched_name_checks_the_targeted_player() {
        let entities = vec![
            ent(7, "Me", EntityKind::Pc, 0.0, 0.0),
            ent(8, "Friend", EntityKind::Pc, 1.0, 0.0),
            ent(9, "Mob", EntityKind::Mob, 2.0, 0.0),
        ];
        let run =
            |line: &str, target| parse_slash_as(line, &entities, target, Some(7), &[], None, None);
        for line in ["/check Nobody", "/c Nobody"] {
            let out = run(line, Some(8));
            assert!(
                matches!(
                    out,
                    SlashOutcome::Command(AgentCommand::CheckTarget {
                        target_id: 8,
                        kind: CheckKind::Check,
                        ..
                    })
                ),
                "{line}: {out:?}"
            );
        }
        for (line, target) in [
            ("/check Nobody", Some(9)),
            ("/check Nobody", None),
            ("/checkname Nobody", Some(8)),
        ] {
            let out = run(line, target);
            assert!(is_command_error(&out, line), "{line} {target:?}: {out:?}");
        }
    }

    /// Aliases come from the install's table, so a command answers to every
    /// spelling the client accepts without Kuluu listing any of them.
    #[test]
    fn an_install_alias_reaches_the_canonical_handler() {
        let entities = vec![ent(7, "Mob", EntityKind::Mob, 0.0, 0.0)];
        for (alias, long) in [
            ("/a", "/attack"),
            ("/ws 1", "/weaponskill 1"),
            ("/c", "/check"),
        ] {
            let by_alias = parse_slash_t(alias, &entities, origin(), Some(7), None);
            let by_long = parse_slash_t(long, &entities, origin(), Some(7), None);
            assert!(
                !matches!(by_long, SlashOutcome::Feedback(CommandFeedback::Silent)),
                "`{long}` reached no handler"
            );
            assert_eq!(
                format!("{by_alias:?}"),
                format!("{by_long:?}"),
                "`{alias}` did not reach the same handler as `{long}`"
            );
        }
    }

    /// LSB names emote 7 `Yes` and emote 26 `Disgusted`; the client also
    /// accepts `/nod` and `/upset`, which only the install's table knows.
    #[test]
    fn an_emote_alias_the_scrape_does_not_name_still_resolves() {
        for (alias, long) in [
            ("/nod", "/yes"),
            ("/upset", "/disgusted"),
            ("/farewell", "/goodbye"),
        ] {
            let by_alias = parse_slash_t(alias, &empty_entities(), origin(), None, None);
            let by_long = parse_slash_t(long, &empty_entities(), origin(), None, None);
            assert_eq!(
                format!("{by_alias:?}"),
                format!("{by_long:?}"),
                "`{alias}` did not resolve to the same emote as `{long}`"
            );
            assert!(
                matches!(by_alias, SlashOutcome::Command(AgentCommand::Emote { .. })),
                "`{alias}` did not emote: {by_alias:?}"
            );
        }
    }

    /// With no table, long forms still answer -- the degradation that keeps
    /// an unrecognised build usable instead of dark; an alias does not,
    /// which is the cost of the missing table.
    #[test]
    fn long_forms_answer_without_an_install_table() {
        let bare = CommandSurface::default();
        assert!(!bare.table_loaded());
        let entities = vec![ent(7, "Goblin", EntityKind::Mob, 3.0, 0.0)];
        let out = parse_slash(
            "/attack",
            &bare,
            &entities,
            origin(),
            Some(7),
            None,
            None,
            &[],
            kuluu_render::fishing_spot::FishingGate::Ready,
            None,
            None,
        );
        assert!(
            matches!(out, SlashOutcome::Command(AgentCommand::Engage { .. })),
            "{out:?}"
        );
        let aliased = parse_slash(
            "/a",
            &bare,
            &entities,
            origin(),
            Some(7),
            None,
            None,
            &[],
            kuluu_render::fishing_spot::FishingGate::Ready,
            None,
            None,
        );
        assert!(is_silent(&aliased), "{aliased:?}");
    }

    #[test]
    fn a_disabled_set_says_so_rather_than_unknown() {
        let mut surface = test_surface();
        surface.enabled.set_enabled(CommandSet::Dev, false);
        let out = parse_slash(
            "\u{002F}\u{002F}noclip",
            &surface,
            &empty_entities(),
            origin(),
            None,
            None,
            None,
            &[],
            kuluu_render::fishing_spot::FishingGate::Ready,
            None,
            None,
        );
        match out {
            SlashOutcome::Feedback(CommandFeedback::ExtensionText(s)) => {
                assert!(s.contains("dev"), "{s}");
                assert!(!s.starts_with("unknown command:"), "{s}");
            }
            other => panic!("expected a disabled-set message, got {other:?}"),
        }
    }

    fn expect_emote(outcome: SlashOutcome) -> (u8, u8, u16, Option<u32>, Option<u16>) {
        match outcome {
            SlashOutcome::Command(AgentCommand::Emote {
                emote_id,
                mode,
                param,
                target_id,
                target_index,
            }) => (emote_id, mode, param, target_id, target_index),
            other => panic!("expected an Emote command, got {other:?}"),
        }
    }

    #[test]
    fn canned_emote_names_are_commands() {
        use ffxi_proto::map::emote::mode;
        let rabbit = ent(9, "Wild Rabbit", EntityKind::Mob, 1.0, 1.0);
        let (id, mode, param, tid, tidx) = expect_emote(parse_slash_t(
            "/wave",
            std::slice::from_ref(&rabbit),
            WireVec3::default(),
            Some(9),
            None,
        ));
        assert_eq!((id, mode, param), (8, mode::ALL, 0));
        assert_eq!((tid, tidx), (Some(9), Some(9)));

        let (_, mode, _, tid, _) = expect_emote(parse_slash_t(
            "/wave motion",
            &[],
            WireVec3::default(),
            None,
            None,
        ));
        assert_eq!(mode, mode::MOTION);
        assert_eq!(tid, None, "no selection -> untargeted");

        // The reference waves for `/wave zzz`.
        let (id, mode, ..) = expect_emote(parse_slash_t(
            "/wave sideways",
            &[],
            WireVec3::default(),
            None,
            None,
        ));
        assert_eq!((id, mode), (8, mode::ALL));
        // /kneel is the emote, not a sit alias.
        let (id, ..) = expect_emote(parse_slash_t(
            "/kneel",
            &[],
            WireVec3::default(),
            None,
            None,
        ));
        assert_eq!(id, 3);
        // HELM emotes are server-initiated only.
        assert!(is_silent(&parse_slash_t(
            "/logging",
            &[],
            WireVec3::default(),
            None,
            None
        )));
    }

    #[test]
    fn jobemote_maps_job_to_param_base() {
        use ffxi_proto::map::emote;
        let (id, _, param, ..) = expect_emote(parse_slash_t(
            "/jobemote war",
            &[],
            WireVec3::default(),
            None,
            None,
        ));
        assert_eq!(id, emote::JOB);
        assert_eq!(param, emote::JOB_PARAM_BASE, "WAR(1) -> 0x1F");
        let (_, _, param, ..) = expect_emote(parse_slash_t(
            "/jobemote RUN",
            &[],
            WireVec3::default(),
            None,
            None,
        ));
        assert_eq!(param, emote::JOB_PARAM_BASE + 21, "RUN(22) -> 0x34");
        for line in ["/jobemote xyz", "/jobemote"] {
            let out = parse_slash_t(line, &[], WireVec3::default(), None, None);
            assert!(is_command_error(&out, line), "{line}: {out:?}");
        }
    }

    #[test]
    fn bell_takes_the_note_words_and_refuses_others() {
        use ffxi_proto::map::emote;
        for bad in ["c6", "c#4", "db4", "0", "9", "31", "30", "18", "h4"] {
            assert_eq!(parse_bell_note(bad), None, "{bad}");
            let line = format!("/bell {bad}");
            let out = parse_slash_t(&line, &[], WireVec3::default(), None, None);
            assert!(is_command_error(&out, &line), "{line}: {out:?}");
        }
        let cases = [
            ("/bell", 6, emote::mode::ALL),
            ("/bell C4", 6, emote::mode::ALL),
            ("/bell c5", 13, emote::mode::ALL),
            ("/bell 1", 6, emote::mode::ALL),
            ("/bell 8", 13, emote::mode::ALL),
            ("/bell A3+", 30, emote::mode::ALL),
            ("/bell a3+ motion", 30, emote::mode::MOTION),
        ];
        for (line, want_param, want_mode) in cases {
            let (id, mode, param, ..) =
                expect_emote(parse_slash_t(line, &[], WireVec3::default(), None, None));
            assert_eq!(id, emote::BELL, "{line}");
            assert_eq!(mode, want_mode, "{line}");
            assert_eq!(param, want_param, "{line}");
        }
    }

    /// The emote fallback runs after the COMMANDS lookup, so an alias equal to
    /// a scraped emote name would silently shadow the emote -- forbid it
    /// (Bell/Job keep dedicated commands with required args).
    #[test]
    fn no_alias_shadows_a_scraped_emote_name() {
        use ffxi_proto::map::emote;
        for &(id, name) in ffxi_vocab::emote_names::EMOTES {
            if emote::HELM_ONLY.contains(&id) || id == emote::BELL || id == emote::JOB {
                continue;
            }
            let lower = name.to_lowercase();
            for (category, cmds) in COMMANDS {
                for cmd in *cmds {
                    assert!(
                        !(cmd.set.is_retail() && cmd.names.contains(&lower.as_str())),
                        "`/{lower}` in `{category}` shadows emote {id}"
                    );
                }
            }
        }
    }

    fn overlay_op(rest: &str) -> OverlayOp {
        match parse_overlay(rest) {
            SlashOutcome::Overlay(op) => op,
            other => panic!("expected an overlay op for `{rest}`, got {other:?}"),
        }
    }

    #[test]
    fn overlay_defaults_to_listing() {
        assert_eq!(overlay_op(""), OverlayOp::List);
        assert_eq!(overlay_op("  "), OverlayOp::List);
        assert_eq!(overlay_op("list"), OverlayOp::List);
    }

    // Overlay directories routinely sit under paths with spaces, so the
    // argument is taken verbatim rather than split into words.
    #[test]
    fn overlay_add_keeps_a_path_with_spaces_intact() {
        assert_eq!(
            overlay_op("add /Users/x/Game/polplugins/DATs/xi view"),
            OverlayOp::Add(std::path::PathBuf::from(
                "/Users/x/Game/polplugins/DATs/xi view"
            ))
        );
    }

    // Clearing (run with no overlays) and resetting (go back to discovery) are
    // different outcomes, and the display list is 1-based.
    #[test]
    fn overlay_clear_reset_and_remove_are_distinct() {
        assert_eq!(overlay_op("clear"), OverlayOp::Clear);
        assert_eq!(overlay_op("reset"), OverlayOp::Reset);
        assert_eq!(overlay_op("remove 1"), OverlayOp::Remove(1));
        assert_eq!(overlay_op("rm 3"), OverlayOp::Remove(3));
    }

    #[test]
    fn overlay_rejects_bad_input_instead_of_guessing() {
        for bad in ["add", "remove", "remove 0", "remove x", "wat"] {
            assert!(
                matches!(
                    parse_overlay(bad),
                    SlashOutcome::Feedback(CommandFeedback::ExtensionText(_))
                ),
                "`/overlay {bad}` must explain itself, not act"
            );
        }
    }

    #[test]
    fn actordiag_targets_self_by_default_and_the_target_on_request() {
        for me in ["", "  ", "self"] {
            assert!(matches!(
                parse_actordiag(me),
                SlashOutcome::ActorDiag { use_target: false }
            ));
        }
        for tgt in ["t", "target", "TARGET"] {
            assert!(matches!(
                parse_actordiag(tgt),
                SlashOutcome::ActorDiag { use_target: true }
            ));
        }
        assert!(matches!(
            parse_actordiag("wat"),
            SlashOutcome::Feedback(CommandFeedback::ExtensionText(_))
        ));
    }

    #[test]
    fn lights_shadowed_takes_a_count_and_rejects_junk() {
        assert!(matches!(
            parse_lights("shadowed 3"),
            SlashOutcome::SetLights(LightsOp::Shadowed(3))
        ));
        assert!(matches!(
            parse_lights("shadowed lots"),
            SlashOutcome::Feedback(CommandFeedback::ExtensionText(_))
        ));
        assert!(matches!(
            parse_lights("threshold 1.2"),
            SlashOutcome::Feedback(CommandFeedback::ExtensionText(_))
        ));
    }

    /// Unique per surface. The same word may name a retail command and a Kuluu
    /// one -- `/emote` sends free-form text as retail does, `//emote` plays a
    /// named one -- but not two on the same surface.
    /// That retail's `/emote` sends free-form text is unverified.

    #[test]
    fn every_agent_command_on_the_chat_surface_reaches_its_handler() {
        let entities = vec![ent(42, "Mob", EntityKind::Mob, 0.0, 0.0)];
        let pos = origin();
        let cur = Some(42);

        let cases: Vec<(&str, fn(&AgentCommand) -> bool)> = vec![
            ("/follow Mob", |c| {
                matches!(c, AgentCommand::Follow { target_id: 42, .. })
            }),
            ("/attack", |c| matches!(c, AgentCommand::Cancel)),
            ("\u{002F}\u{002F}pathto 1 2 3", |c| {
                matches!(c, AgentCommand::PathTo { .. })
            }),
            ("\u{002F}\u{002F}cancel", |c| {
                matches!(c, AgentCommand::Cancel)
            }),
            ("\u{002F}\u{002F}bankwhenfull 60 12345", |c| {
                matches!(
                    c,
                    AgentCommand::BankWhenFull {
                        threshold: 60,
                        mog_house_zoneline: 12345
                    }
                )
            }),
            ("/say hello", |c| {
                matches!(c, AgentCommand::Chat { kind: 0, .. })
            }),
            ("/party hello", |c| {
                matches!(c, AgentCommand::Chat { kind: 4, .. })
            }),
            (
                "/assistj hello assist",
                |c| matches!(c, AgentCommand::Chat { kind: 0x22, text } if text == "hello assist"),
            ),
            (
                "/assiste hello assist e",
                |c| matches!(c, AgentCommand::Chat { kind: 0x23, text } if text == "hello assist e"),
            ),
            (
                "/aj hello assist",
                |c| matches!(c, AgentCommand::Chat { kind: 0x22, text } if text == "hello assist"),
            ),
            (
                "/ae hello assist e",
                |c| matches!(c, AgentCommand::Chat { kind: 0x23, text } if text == "hello assist e"),
            ),
            ("/tell Bob hi", |c| matches!(c, AgentCommand::Tell { .. })),
            ("\u{002F}\u{002F}zonechange 42", |c| {
                matches!(c, AgentCommand::RequestZoneChange { line_id: 42 })
            }),
            ("\u{002F}\u{002F}snapshot", |c| {
                matches!(c, AgentCommand::Snapshot)
            }),
            ("/magic 1 42", |c| {
                matches!(
                    c,
                    AgentCommand::Action {
                        kind: ActionKind::CastMagic { .. },
                        ..
                    }
                )
            }),
            ("/weaponskill 1 42", |c| {
                matches!(
                    c,
                    AgentCommand::Action {
                        kind: ActionKind::Weaponskill { .. },
                        ..
                    }
                )
            }),
            ("/jobability 1 42", |c| {
                matches!(
                    c,
                    AgentCommand::Action {
                        kind: ActionKind::JobAbility { .. },
                        ..
                    }
                )
            }),
            ("/item 0 4 4112 42", |c| {
                matches!(c, AgentCommand::UseItem { .. })
            }),
        ];
        for (slash, pred) in &cases {
            // Engaged, so the weapon skill passes its battle gate.
            let out = parse_slash(
                slash,
                &test_surface(),
                &entities,
                pos,
                cur,
                None,
                None,
                &[],
                kuluu_render::fishing_spot::FishingGate::Ready,
                cur,
                None,
            );
            match out {
                SlashOutcome::Command(ref cmd) => assert!(
                    pred(cmd),
                    "slash `{slash}` dispatched the wrong variant: {cmd:?}"
                ),
                SlashOutcome::Quit => {}
                other => panic!("slash `{slash}` did not yield Command: {other:?}"),
            }
        }
    }

    #[test]
    fn sit_on_and_off() {
        match parse_slash_t("/sit on", &empty_entities(), origin(), None, None) {
            SlashOutcome::SetSitStance(t) => assert_eq!(t, SitToggle::On),
            other => panic!("expected SetSitStance(On), got {other:?}"),
        }
        match parse_slash_t("/sit off", &empty_entities(), origin(), None, None) {
            SlashOutcome::SetSitStance(t) => assert_eq!(t, SitToggle::Off),
            other => panic!("expected SetSitStance(Off), got {other:?}"),
        }
    }

    #[test]
    fn names_are_unique_within_a_surface() {
        let mut seen = std::collections::HashMap::new();
        for (category, cmds) in COMMANDS {
            for cmd in *cmds {
                for name in cmd.names {
                    let key = (cmd.set.is_retail(), *name);
                    if let Some(prev) = seen.insert(key, *category) {
                        panic!(
                            "`{}{name}` is registered twice (in `{prev}` and `{category}`)",
                            cmd.prefix()
                        );
                    }
                }
            }
        }
    }

    /// A Retail entry must name a command this client actually has, or Kuluu
    /// has invented a name and called it vanilla. The stand-in table carries
    /// only what the suite exercises; the install-gated check is in ffxi-dat,
    /// so names the stand-in lacks are skipped.
    #[test]
    fn every_retail_name_is_a_canonical_in_the_install_table() {
        let surface = test_surface();
        for (category, cmds) in COMMANDS {
            for cmd in cmds.iter().filter(|c| c.set.is_retail()) {
                for name in cmd.names {
                    let Some(id) = surface.id_for(name) else {
                        continue;
                    };
                    assert_eq!(
                        surface.canonical(name),
                        *name,
                        "`/{name}` in `{category}` is an alias of command {id:#06x}, not its \
                         long form"
                    );
                }
            }
        }
    }
}
