use bevy::prelude::{App, Plugin, Resource};
use ffxi_dat::spell_info::MagicType;
use ffxi_vocab::valid_target::TargetFlags;
use kuluu_render::Preset;
use kuluu_snapshot::{Entity as WireEntity, Vec3 as WireVec3};

use kuluu_session::state::{
    ActionKind, AgentCommand, CheckKind, ConfigFlag, FlagChange, HealMode, ReqLogoutKind,
    StyleLockMode,
};

use crate::view_native::client_options::{OptionCommand, OptionRequest, Switch};
use crate::view_native::command_surface::{
    self, error_message, system_message, CommandFeedback, CommandSet, CommandSurface,
    MessageResource, PetCommandVocabulary, Surface, EXTENSION_HELP_NAMES, EXTENSION_PREFIX,
    FIRST_PARTY_OWNER,
};

mod item;
pub use item::ItemActionDispatchPlugin;
pub(crate) use item::{submit_action, ItemSubmissionBoundary, ItemUseRequest};

const MAX_ZONE_ID: u16 = 600;

/// Retail wraps an action name containing spaces in these (`/ma "Cure II"
/// <me>`), so an argument list cannot simply split on whitespace.
const ARG_QUOTE: char = '"';
const TARGET_TOKEN_OPEN: char = '<';
const TARGET_TOKEN_CLOSE: char = '>';
const SELF_TARGET_TOKEN: &str = "<me>";
const CURRENT_TARGET_TOKEN: &str = "<t>";
const STNPC_FLAGS: TargetFlags = TargetFlags(TargetFlags::NPC | TargetFlags::ENEMY);

/// Party and alliance target tokens, in the one index space the client keeps
/// them in: `<p0>`..`<p5>` are the player's own party, then the two alliance
/// parties. FFXiMain.dll carries the token list in .data as 8-byte records
/// (char* name, u32 packed kind and slot index), and the slot index runs
/// straight through all eighteen without restarting per party (KNOWN_CLIENTS
/// retail-2026-09, RVA 0x00357860).
const PARTY_TARGET_TOKENS: &[&str] = &[
    "<p0>", "<p1>", "<p2>", "<p3>", "<p4>", "<p5>", "<a10>", "<a11>", "<a12>", "<a13>", "<a14>",
    "<a15>", "<a20>", "<a21>", "<a22>", "<a23>", "<a24>", "<a25>",
];

/// vendor/server/src/map/packets/s2c/0x0dd_group_list.cpp — an alliance is
/// three parties of this many.
const PARTY_SLOTS: usize = 6;

/// Retail's sub-target tokens: the bare form opens the cursor on the action's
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
    (
        "<stpt>",
        Some(
            ffxi_vocab::valid_target::TargetFlags::SELF
                | ffxi_vocab::valid_target::TargetFlags::PLAYER_PARTY,
        ),
    ),
    (
        "<stal>",
        Some(
            ffxi_vocab::valid_target::TargetFlags::SELF
                | ffxi_vocab::valid_target::TargetFlags::PLAYER_PARTY
                | ffxi_vocab::valid_target::TargetFlags::PLAYER_ALLIANCE,
        ),
    ),
];
const BATTLE_TARGET_TOKEN: &str = "<bt>";
const PET_TARGET_TOKEN: &str = "<pet>";

/// Retail target tokens Kuluu parses but has no state to answer with yet, kept
/// apart from a typo so the two report differently.
const UNRESOLVED_TARGET_TOKENS: &[&str] = &["<ft>", "<ht>", "<r>", "<scan>", "<lastst>"];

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
    /// The reactor's engaged target, retail's `<bt>`.
    battle_target: Option<u32>,
    /// The player's own pet by act_index, retail's `<pet>`.
    self_pet_targid: Option<u16>,
    facts: SlashFacts<'a>,
}

/// What a handler reads about the player and the install beyond the scene.
/// The default knows nothing, and a handler then refuses nothing on these
/// grounds.
#[derive(Clone, Copy, Default)]
pub struct SlashFacts<'a> {
    /// Spells the player has learned. `None` until the server's list arrives.
    pub spells_known: Option<&'a [u16]>,
    /// What `/equip` reads. `None` makes every `/equip` silent.
    pub gear: Option<GearFacts<'a>>,
    /// The entity picked for a held line's `<st>`. A check's sub-target
    /// token resolves to it; without it the check holds for a pick.
    pub sub_target_pick: Option<u32>,
    /// The player's job and pet abilities. `None` until the server's lists
    /// arrive; `/pet` and `/bstpet` then name nothing.
    pub abilities: Option<AbilityFacts<'a>>,
    /// The server reports the drawn-weapon stance even when the battle target has disappeared.
    pub attack_stance: bool,
    /// The player rides a mount, as the server's own status reports it.
    pub mounted: bool,
    /// An event frame is up.
    pub in_event: bool,
    /// The party member `/focustarget` holds, while focus targeting is on.
    pub focus_target: Option<u32>,
    /// The non-player the F8 rule picks now, which `/targetnpc` selects.
    pub nearest_non_player: Option<u32>,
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
    /// The names a typed item may match: the list name, such as "Willow
    /// Fish. Rod", and the log name, such as "willow fishing rod". The
    /// reference equipped the rod from its log name (survey ref-sh5).
    pub item_names: &'a dyn Fn(u16) -> Vec<String>,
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
/// claims is rejected.
#[derive(Resource, Default)]
pub struct SlashCommandRegistry {
    groups: Vec<(&'static str, &'static [Command])>,
}

impl SlashCommandRegistry {
    pub(crate) fn register(
        &mut self,
        title: &'static str,
        group: &'static [Command],
    ) -> Result<(), String> {
        for command in group {
            for name in command.names {
                if commands(self).any(|c| c.names.contains(name)) {
                    return Err(format!("slash command /{name} already has an owner"));
                }
            }
        }
        self.groups.push((title, group));
        Ok(())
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
        usage: "add <name> | leave | breakup",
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
];

/// The first word after the command is the whole argument; the reference
/// set ON for `/autotarget on zzz`.
fn option_command(c: &SlashCtx, command: OptionCommand) -> SlashOutcome {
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
        "",
        "report the layout control style"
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
        usage: "",
        summary: "register your search comment",
        handler: |c| {
            if !c.rest.trim().is_empty() {
                return command_error(c);
            }
            SlashOutcome::CommandWithFeedback {
                command: AgentCommand::RegisterSearchComment,
                feedback: CommandFeedback::game_message(
                    MessageResource::Notices,
                    SEARCH_COMMENT_REGISTERED,
                ),
            }
        },
    },
];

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
/// current area, `/search all` for every known area, and `/search <job>
/// <min>-<max>` for the current area with a job and a level range. The
/// requests and lines are observed (docs/slash-command-november-followup-observations.json
/// `player_search`, docs/search-filter-region-observations-20261201.json);
/// other filters are not, so a line with them names the gap.
pub(crate) const SEARCH_COMMANDS: &[Command] = &[Command {
    names: &["search"],
    set: CommandSet::Retail,
    usage: "[all | job] [level[-level]]",
    summary: "search for players in this area, with a job or levels, or with all in every area",
    handler: parse_search,
}];

/// The observed words: nothing, `all`, a job, a level or range, or a job
/// then a level or range. A job is a three-letter code for ids 1 to 22.
fn search_words(
    rest: &str,
) -> Option<(
    kuluu_snapshot::PlayerSearchScope,
    crate::view_native::text_input::SearchFilter,
)> {
    use crate::view_native::text_input::SearchFilter;
    use kuluu_snapshot::PlayerSearchScope;
    let words: Vec<&str> = rest.split_whitespace().collect();
    match words.as_slice() {
        [] => return Some((PlayerSearchScope::CurrentArea, SearchFilter::default())),
        [word] if word.eq_ignore_ascii_case("all") => {
            return Some((PlayerSearchScope::World, SearchFilter::default()));
        }
        _ => {}
    }
    let (job, levels) = match words.as_slice() {
        [one] => match search_job(one) {
            Some(job) => (Some(job), None),
            None => (None, Some(search_levels(one)?)),
        },
        [job, levels] => (Some(search_job(job)?), Some(search_levels(levels)?)),
        _ => return None,
    };
    Some((PlayerSearchScope::CurrentArea, SearchFilter { job, levels }))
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
    use crate::view_native::text_input::{PlayerSearchSubmit, SearchOrigin};
    let Some((scope, filter)) = search_words(c.rest) else {
        return unsupported(c);
    };
    SlashOutcome::PlayerSearch(PlayerSearchSubmit {
        scope,
        origin: SearchOrigin::Command,
        filter,
        zone: None,
        name: None,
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
        // Kuluu has no Monstrosity form, and the reference refuses every
        // form for a player who is not a monster.
        handler: command_error,
    },
    Command {
        names: &["mount"],
        set: CommandSet::Retail,
        usage: "<name>",
        summary: "call a mount",
        handler: parse_mount,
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
        // Kuluu keeps no equipment sets, and the reference refuses the
        // number of a set that holds nothing.
        handler: command_error,
    },
    Command {
        names: &["lockstyleset"],
        set: CommandSet::Retail,
        usage: "[number]",
        summary: "lock your style to an equipment set",
        handler: |c| {
            if c.rest.is_empty() {
                style_lock(StyleLockMode::Set)
            } else {
                // No equipment set exists to take the style from.
                command_error(c)
            }
        },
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

/// The name selects the mount by its place in the install's table. The
/// reference sends the request without checking that the player owns the
/// mount; the server answers.
fn parse_mount(c: &SlashCtx) -> SlashOutcome {
    // The reference refused before sending anything.
    if c.facts.mounted {
        return SlashOutcome::Feedback(CommandFeedback::game_message(
            MessageResource::Errors,
            error_message::WHILE_MOUNTED,
        ));
    }
    let args = split_command_args(c.rest);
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

/// `book N` and `set N` print nothing in the reference for N of 1 or more.
/// Kuluu has no macro palette to turn, so the accepted forms do nothing.
fn macro_palette(c: &SlashCtx) -> SlashOutcome {
    let args = split_command_args(c.rest);
    match (args.first().map(String::as_str), args.get(1)) {
        (Some("book" | "set"), Some(number)) if number.parse::<u32>().is_ok_and(|n| n >= 1) => {
            SILENT
        }
        _ => command_error(c),
    }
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

/// `/fish`, registered by `FishingInputPlugin`. Omitting that plugin leaves
/// the word unclaimed.
pub(crate) const FISHING_COMMANDS: &[Command] = &[Command {
    names: &["fish"],
    set: CommandSet::Retail,
    usage: "",
    summary: "cast a line (drives the fishing mini-game)",
    // The native preflight follows research/xim FishingStartEvent.kt
    // implementation history. Target effects use the recorded outcome contract.
    handler: |c| SlashOutcome::FishingAttempt(c.fishing),
}];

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

/// The reference picks the F8 choice and does not cycle: a second `/targetnpc` kept
/// the same mob (kuluu-next-f6s0.22.17).
fn target_nearest_npc(c: &SlashCtx) -> SlashOutcome {
    match c.facts.nearest_non_player {
        Some(id) => SlashOutcome::SetTarget(Some(id)),
        None => SILENT,
    }
}

#[cfg(feature = "enhanced-targetname")]
fn target_by_name(c: &SlashCtx) -> SlashOutcome {
    let name = c.rest.trim();
    if name.is_empty() {
        return extension_text(format!(
            "{EXTENSION_PREFIX}{cmd}: usage: {EXTENSION_PREFIX}{cmd} <name>",
            cmd = c.cmd
        ));
    }
    let needle = name.to_ascii_lowercase();
    // Stable areas name several actors alike (two "Chocobo"s at the stables);
    // the nearest is the one the player is standing in front of.
    let nearest = c
        .entities
        .iter()
        .filter(|e| {
            NPC_TARGET_KINDS.contains(&e.kind)
                && e.name
                    .as_deref()
                    .is_some_and(|n| n.to_ascii_lowercase() == needle)
        })
        .min_by(|a, b| sq_dist(a.pos, c.self_pos).total_cmp(&sq_dist(b.pos, c.self_pos)));
    match nearest {
        Some(e) => SlashOutcome::SetTarget(Some(e.id)),
        None => extension_text(format!("{EXTENSION_PREFIX}{}: no {name} in sight", c.cmd)),
    }
}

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

/// A retail command Kuluu answers only in part. The line names the gap until
/// the missing form exists.
fn unsupported(c: &SlashCtx) -> SlashOutcome {
    extension_text(format!("/{}: {UNSUPPORTED_SUFFIX}", c.cmd))
}

const UNSUPPORTED_SUFFIX: &str = "not supported yet";

const COMMANDS: &[(&str, &[Command])] = &[
    (
        "Help",
        &[
            Command {
                names: &["help", "?"],
                set: CommandSet::Retail,
                usage: "",
                summary: "list the retail commands this client answers",
                handler: |c| {
                    extension_text(render_help_with(c.surface, c.registry, Surface::Retail))
                },
            },
            Command {
                names: EXTENSION_HELP_NAMES,
                set: CommandSet::Core,
                usage: "",
                summary: "list Kuluu's own commands",
                handler: |c| {
                    extension_text(render_help_with(c.surface, c.registry, Surface::Extension))
                },
            },
        ],
    ),
    (
        "Movement & Navigation",
        &[
            Command {
                names: &["follow"],
                set: CommandSet::Retail,
                usage: "[name]",
                summary: "follow target or current selection",
                handler: |c| match resolve_target_or_current(
                    c.rest,
                    c.entities,
                    c.self_pos,
                    c.current_target,
                ) {
                    Some(id) => SlashOutcome::Command(AgentCommand::Follow {
                        target_id: id,

                        distance: 0.0,
                    }),
                    None => command_error(c),
                },
            },
            Command {
                names: &["pathto"],
                set: CommandSet::Dev,
                usage: "<x> <y> [z] | <name> | target",
                summary: "pathfind (navmesh, stays on mesh): coords (z optional), fuzzy zone-line/entity, or current target",
                handler: |c| {
                    parse_pathto(
                        c.rest,
                        c.entities,
                        c.self_pos,
                        c.current_target,
                        c.zone_id,
                        false,
                    )
                },
            },
            Command {
                names: &["pathtoforce", "pathtof"],
                set: CommandSet::Dev,
                usage: "<x> <y> [z] | <name> | target",
                summary: "pathfind ignoring collision (straight-lines through walls when no route -- stuck-recovery)",
                handler: |c| {
                    parse_pathto(
                        c.rest,
                        c.entities,
                        c.self_pos,
                        c.current_target,
                        c.zone_id,
                        true,
                    )
                },
            },
            Command {
                names: &["warp"],
                set: CommandSet::Dev,
                usage: "<x> <y> [z] | <name> | target",
                summary: "debug teleport (Move): coords (z optional), fuzzy zone-line/entity, or target",
                handler: |c| {
                    parse_warp(c.rest, c.entities, c.self_pos, c.current_target, c.zone_id)
                },
            },
            Command {
                names: &["zones"],
                set: CommandSet::Dev,
                usage: "",
                summary: "list zone-line destinations from current zone",
                handler: |c| parse_zones(c.zone_id),
            },
            Command {
                names: &["navmesh"],
                set: CommandSet::Dev,
                usage: "[on|off]",
                summary: "toggle the navmesh debug overlay",
                handler: |c| parse_navmesh(c.rest),
            },
            Command {
                names: &["navinfo"],
                set: CommandSet::Dev,
                usage: "",
                summary: "report navmesh snap status at current position",
                handler: |_| SlashOutcome::NavInfo,
            },
            Command {
                names: &["whereami", "pos"],
                set: CommandSet::Dev,
                usage: "",
                summary: "print self position and zone id",
                handler: |c| {
                    extension_text(format!(
                        "self_pos: x={:.2} y={:.2} z={:.2}  zone={}",
                        c.self_pos.x,
                        c.self_pos.y,
                        c.self_pos.z,
                        c.zone_id.map_or("?".to_string(), |z| z.to_string()),
                    ))
                },
            },
        ],
    ),
    (
        "Combat & Targeting",
        &[
            Command {
                names: &["attack"],
                set: CommandSet::Retail,
                usage: "[on|off|name]",
                summary: "engage, switch targets, or disengage",
                handler: parse_attack,
            },
            // The install's command table has no such word, so it is Kuluu's.
            Command {
                names: &["attackoff"],
                set: CommandSet::Retail,
                usage: "",
                summary: "one-shot attack-off packet on current target",
                handler: |c| match c.current_target {
                    Some(id) => match c.entities.iter().find(|e| e.id == id) {
                        Some(ent) => SlashOutcome::Command(AgentCommand::Action {
                            target_id: ent.id,
                            target_index: ent.act_index,
                            kind: ActionKind::AttackOff,
                        }),
                        None => SILENT,
                    },
                    None => SILENT,
                },
            },
            Command {
                names: &["dig"],
                set: CommandSet::Retail,
                usage: "",
                summary: "chocobo dig at current position (must be mounted on a chocobo)",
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
                        kind: ActionKind::ChocoboDig,
                    })
                },
            },
            Command {
                names: &["assist"],
                set: CommandSet::Retail,
                usage: "[name]",
                summary: "assist target (inherit their target)",
                handler: |c| match resolve_action_target(
                    c.rest,
                    c.entities,
                    c.self_pos,
                    c.current_target,
                ) {
                    Some((id, idx)) => SlashOutcome::Command(AgentCommand::Action {
                        target_id: id,
                        target_index: idx,
                        kind: ActionKind::Assist,
                    }),
                    None => SILENT,
                },
            },
            Command {
                names: &["target"],
                set: CommandSet::Retail,
                usage: "[name]",
                summary: "set or clear current target",
                handler: |c| {
                    if c.rest.is_empty() {
                        SlashOutcome::SetTarget(None)
                    } else {
                        match resolve_name(c.rest, c.entities, c.self_pos) {
                            Some(ent) => SlashOutcome::SetTarget(Some(ent.id)),
                            None => SILENT,
                        }
                    }
                },
            },
            Command {
                names: &["focustarget"],
                set: CommandSet::Retail,
                usage: "[name]",
                summary: "focus a party member as a second target; again to clear",
                handler: focus_target_command,
            },
            Command {
                names: &["targetnpc"],
                set: CommandSet::Retail,
                usage: "",
                summary: "target the nearest NPC or mob in view ahead",
                handler: target_nearest_npc,
            },
            #[cfg(feature = "enhanced-targetname")]
            Command {
                names: &["targetname"],
                set: CommandSet::Core,
                usage: "<name>",
                summary: "target the nearest NPC/mob/pet with this exact name",
                handler: |c| target_by_name(c),
            },
            Command {
                names: &["targetbnpc"],
                set: CommandSet::Retail,
                usage: "",
                summary: "cycle nearest enemy (mobs only)",

                handler: |c| {
                    let kinds = [kuluu_snapshot::EntityKind::Mob];
                    match cycle_kind_filtered(
                        c.entities,
                        c.self_pos,
                        c.current_target,
                        &kinds,
                        false,
                    ) {
                        Some(id) => SlashOutcome::SetTarget(Some(id)),
                        None => SILENT,
                    }
                },
            },
            Command {
                names: &["debug", "dbg", "nearby", "entities"],
                set: CommandSet::Dev,
                usage: "[name|id|heights]",
                summary: "dump current target + nearby entities (or one entity in detail)",
                handler: |c| parse_debug(c.rest, c.entities, c.self_pos, c.current_target),
            },
            Command {
                names: &["check", "checkname", "checkparam"],
                set: CommandSet::Retail,
                usage: "[name]",
                summary: "check target -- strength / name / parameters",
                handler: |c| match check_target(c) {
                    Some(CheckArg::Hold(narrow)) => SlashOutcome::HoldForSubTarget { narrow },
                    Some(CheckArg::Entity(id, idx)) => SlashOutcome::Command(AgentCommand::CheckTarget {
                        target_id: id,
                        target_index: idx,
                        kind: match c.cmd {
                            "checkname" => CheckKind::CheckName,
                            "checkparam" => CheckKind::CheckParam,
                            _ => CheckKind::Check,
                        },
                    }),
                    None => command_error(c),
                },
            },
            Command {
                names: &["magic"],
                set: CommandSet::Retail,
                usage: "<spell> [target]",
                summary: "cast a spell",
                handler: parse_cast,
            },
            Command {
                names: &["weaponskill"],
                set: CommandSet::Retail,
                usage: "<name> [target]",
                summary: "weapon skill",
                handler: parse_weaponskill,
            },
            Command {
                names: &["jobability"],
                set: CommandSet::Retail,
                usage: "<name> [target]",
                summary: "job ability",
                handler: parse_job_ability,
            },
            Command {
                names: &["shoot"],
                set: CommandSet::Retail,
                usage: "[target]",
                summary: "ranged attack",
                handler: parse_ranged_attack,
            },
            item::NUMERIC_ITEM_COMMAND,
            Command {
                names: &["equip"],
                set: CommandSet::Retail,
                usage: "<slot> <item>",
                summary: "equip an item by name",
                handler: parse_equip,
            },
            Command {
                names: &["cancel"],
                set: CommandSet::Agent,
                usage: "",
                summary: "cancel current reactor goal / action",
                handler: |_| SlashOutcome::Command(AgentCommand::Cancel),
            },
            Command {
                names: &["raw"],
                set: CommandSet::Agent,
                usage: "<attack|attackoff> [name]",
                summary: "low-level Action packet (bypasses reactor)",

                handler: |c| parse_raw(c.rest, c.entities, c.self_pos, c.current_target),
            },
        ],
    ),
    (
        "Chat",
        &[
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
                handler: |c| chat_channel_or_error(c, kuluu_render::input_mode::ChatComposeChannel::Linkshell1),
            },
            Command {
                names: &["linkshell2"],
                set: CommandSet::Retail,
                usage: "<text>",
                summary: "second linkshell chat",
                handler: |c| chat_channel_or_error(c, kuluu_render::input_mode::ChatComposeChannel::Linkshell2),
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
        ],
    ),
    (
        "Emotes",
        &[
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
        ],
    ),
    (
        "Status & Menus",
        &[
            // "kneel" is deliberately NOT an alias here: retail /kneel is the
            // canned emote (id 3), resolved via the emote fallback.
            Command {
                names: &["random"],
                set: CommandSet::Retail,
                usage: "",
                summary: "roll a die; players in range see the result",
                handler: |_| SlashOutcome::Command(AgentCommand::RollDice),
            },
            Command {
                names: &["sit"],
                set: CommandSet::Retail,
                usage: "[on|off]",
                summary: "sit (locks movement; any movement key stands)",

                handler: |c| parse_sit(c.rest),
            },
            Command {
                names: &["heal"],
                set: CommandSet::Retail,
                usage: "[on|off]",
                summary: "toggle resting (CAMP)",

                handler: |c| parse_heal(c.rest),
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
                // The reference opens the map whatever follows the word.
                handler: |_| SlashOutcome::OpenMap,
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
                usage: "[show|hide|toggle]",
                summary: "toggle the Vana'diel clock widget (same state as the Current Time menu entry)",
                handler: |c| parse_clock(c.rest),
            },
        ],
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
                names: &["overlay"],
                set: CommandSet::Dev,
                usage: "[list|add <dir>|remove <n>|clear|reset]",
                summary: "inspect and override the DAT overlay search path",
                handler: |c| parse_overlay(c.rest),
            },
            Command {
                names: &["actordiag"],
                set: CommandSet::Dev,
                usage: "[target]",
                summary: "diagnose missing PC body parts (head/face) against the install",
                handler: |c| parse_actordiag(c.rest),
            },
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
            Command {
                names: &["load_mmb", "loadmmb"],
                set: CommandSet::Dev,
                usage: "<file_id> <chunk_idx>",
                summary: "spawn MMB model at self_pos (debug overlay)",
                handler: |c| parse_load_mmb(c.rest, c.self_pos),
            },
            Command {
                names: &["load_mmb_on", "loadmmbon"],
                set: CommandSet::Dev,
                usage: "<entity_id> <file_id> <chunk_idx>",
                summary: "attach MMB model under a tracked entity (debug)",
                handler: |c| parse_load_mmb_on(c.rest),
            },
            Command {
                names: &["load_mzb", "loadmzb"],
                set: CommandSet::Dev,
                usage: "<file_id> [chunk_idx]",
                summary: "load MZB mesh-library at self_pos (debug overlay)",
                handler: |c| parse_load_mzb(c.rest, c.self_pos),
            },
            Command {
                names: &["subarea", "subareas"],
                set: CommandSet::Dev,
                usage: "[<sub_area_id>|here]",
                summary: "list this zone's building interiors, or load one as an overlay (debug)",
                handler: |c| parse_sub_area(c.rest, c.self_pos),
            },
            Command {
                names: &["fps"],
                set: CommandSet::Dev,
                usage: "<max>",
                summary: "set target frame rate",
                handler: |c| parse_fps(c.rest),
            },
            Command {
                names: &["capture"],
                set: CommandSet::Dev,
                usage: "[on|off|toggle]",
                summary: "screen-capture-friendly mode (disables framepace; avoids QuickTime lockup)",
                handler: |c| parse_capture(c.rest),
            },
            Command {
                names: &["screenshot", "ss"],
                set: CommandSet::Dev,
                usage: "[path.png]",
                summary: "capture primary window to PNG (default: screenshot-N.png in CWD)",
                handler: |c| parse_screenshot(c.rest),
            },
            Command {
                names: &["drawdistance", "dd"],
                set: CommandSet::Dev,
                usage: "[setworld|setmob] [N]",
                summary: "set draw distance",
                handler: |c| parse_drawdistance(c.rest),
            },
            Command {
                names: &["copy"],
                set: CommandSet::Dev,
                usage: "[n]",
                summary: "copy the last n system-toast lines to the clipboard (default 1)",

                handler: |c| {
                    if c.rest.is_empty() {
                        SlashOutcome::CopyToasts { n: 1 }
                    } else {
                        match c.rest.parse::<usize>() {
                            Ok(n) if n > 0 => SlashOutcome::CopyToasts { n },
                            _ => extension_text(format!(
                                "/copy: expected a positive integer, got `{}`",
                                c.rest
                            )),
                        }
                    }
                },
            },
            Command {
                names: &["bgm"],
                set: CommandSet::Dev,
                usage: "<track_id>",
                summary: "audition a BGM track id (synthetic 0x05F slot 0)",
                handler: |c| match c.rest.parse::<u16>() {
                    Ok(id) => SlashOutcome::PlayBgm { track_id: id },
                    Err(_) => extension_text("/bgm <track_id>".into()),
                },
            },
            Command {
                names: &["sfx"],
                set: CommandSet::Dev,
                usage: "<se_id>",
                summary: "fire a one-shot SE by numeric id",
                handler: |c| match c.rest.parse::<u32>() {
                    Ok(id) => SlashOutcome::PlaySfx { se_id: id },
                    Err(_) => extension_text("/sfx <se_id>".into()),
                },
            },
            Command {
                names: &["look"],
                set: CommandSet::Dev,
                usage: "[name|act_index]",
                summary: "print decoded LookData (race/gear) for an entity",
                handler: |c| parse_look(c.rest, c.entities, c.self_pos, c.current_target),
            },
            Command {
                names: &["zonegeom"],
                set: CommandSet::Dev,
                usage: "[off|collision|all|toggle]",
                summary: "MZB overlay visibility (collision-only vs decorative)",
                handler: |c| parse_zonegeom(c.rest),
            },
            Command {
                names: &["zoneline", "zonelines"],
                set: CommandSet::Dev,
                usage: "[off|pillar|gate|toggle]",
                summary: "zone-line trigger markers -- off (retail-faithful, default), pillar (debug column), or gate (real oriented footprint)",
                handler: |c| parse_zoneline(c.rest),
            },
            Command {
                names: &["weather"],
                set: CommandSet::Dev,
                usage: "<id|name>",
                summary: "client-side weather override (e.g. `rain`, `none`, `12`); lasts until the next server WEATHER packet",

                handler: |c| parse_weather(c.rest),
            },
            Command {
                names: &["debugchat"],
                set: CommandSet::Dev,
                usage: "[on|off|toggle]",
                summary: "show or hide the debug chat window",
                handler: |c| parse_debugchat(c.rest),
            },
            Command {
                names: &["devhud"],
                set: CommandSet::Dev,
                usage: "[on|off|toggle]",
                summary: "development diagnostics panel and stage bars; individual panels are in the Debug menu",
                handler: |c| parse_devhud(c.rest),
            },
            Command {
                names: &["netstat", "network"],
                set: CommandSet::Dev,
                usage: "[on|off|toggle]",
                summary: "network health indicator (S/R baud, connection %, send/recv arrows)",
                handler: |c| parse_netstat(c.rest),
            },
            Command {
                names: &["noclip"],
                set: CommandSet::Dev,
                usage: "[on|off|toggle]",
                summary: "debug: bypass client-side wall collision (grounding stays on); same state as the Debug menu NoClip row",
                handler: |c| parse_noclip(c.rest),
            },
            Command {
                names: &["renderscale", "rscale"],
                set: CommandSet::Dev,
                usage: "[25-200 | 0.25-2.0]",
                summary: "3D render scale: <100% renders the world at lower res and upscales (perf); >100% supersamples. HUD stays native. Bare `\u{002F}\u{002F}renderscale` reports it.",
                handler: |c| parse_renderscale(c.rest),
            },
            Command {
                names: &["lights", "lanterns"],
                set: CommandSet::Dev,
                usage: "[on|off | shadowed N | flicker on|off]",
                summary: "Enhanced dynamic lights: shadow maps from the N nearest DAT lamps; bare `\u{002F}\u{002F}lights` lists state",
                handler: |c| parse_lights(c.rest),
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
    render_help_with(surface, &SlashCommandRegistry::default(), which)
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
    Command(AgentCommand),
    Commands(Vec<AgentCommand>),
    /// A command whose line the client prints itself as it sends.
    CommandWithFeedback {
        command: AgentCommand,
        feedback: CommandFeedback,
    },

    FishingAttempt(kuluu_render::fishing_spot::FishingGate),

    SetTarget(Option<u32>),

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

    SetSitStance(SitToggle),

    ApplyKeybinds(KeybindUpdate),

    /// The Map window, opened with no parent menu.
    OpenMap,
    /// Opens the Key Items categories as their own menu, so one Escape
    /// returns to the world.
    OpenKeyItems,

    /// Silent parentless provider entry; the host bridge validates current ownership and page readiness.
    OpenProviderDirect {
        route: kuluu_render::hud::menu_navigation::MenuRoute,
        page: kuluu_render::hud::menu_navigation::MenuPageId,
    },

    /// A storage container command; the storage window's owner answers it.
    OpenStorage(StorageCommandIssued),

    /// A player search command; the player search owner sends it.
    PlayerSearch(crate::view_native::text_input::PlayerSearchSubmit),

    /// The action wants retail's sub-target cursor: `<st>` and its narrowed
    /// forms, or an action typed with no target argument.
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
    /// retail-faithful path is the Map screen's Wide Scan submenu.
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

    /// `Some(scale)` sets the 3D render scale (0.25-2.0); `None` reports it.
    SetRenderScale(Option<f32>),

    SetZoneLines(ZoneLineOp),

    SetLights(LightsOp),

    SetMinimap(MinimapOp),

    /// A client option command, answered by the option commands plugin.
    ClientOption(crate::view_native::client_options::OptionRequest),

    Overlay(OverlayOp),

    SetTargetFps(Option<u32>),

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
    registry
        .register("Action shorthand", ACTION_SHORTHAND_COMMANDS)
        .unwrap();
    registry.register("Item actions", item::COMMANDS).unwrap();
    registry.register("Search", SEARCH_COMMANDS).unwrap();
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
    // Kick and leader take the first name and ignore later words. The
    // reference sends them for any name. With no name it prints the spelling
    // line before the command error.
    let named: Option<fn(String) -> AgentCommand> = if operation.eq_ignore_ascii_case("kick") {
        Some(|name| AgentCommand::PartyKick { name })
    } else if operation.eq_ignore_ascii_case("leader") {
        Some(|name| AgentCommand::PartyLeader { name })
    } else {
        None
    };
    if let Some(command) = named {
        return match name {
            Some(name) => SlashOutcome::Command(command(name.into())),
            None => SlashOutcome::Feedback(CommandFeedback::CommandErrorWithCause {
                cause: crate::view_native::command_surface::notice_message::NAME_SPELLING,
                echo: c.line.to_owned(),
            }),
        };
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

fn dispatch_retail(surface: &CommandSurface, word: &str, ctx: &SlashCtx) -> SlashOutcome {
    if let Some(command) =
        commands(ctx.registry).find(|c| c.set.is_retail() && c.names.contains(&word))
    {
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
const BARE_COMMAND_ERRORS: &[&str] = &[
    "volunteer",
    "translate",
    "befriend",
    "recast",
    "mailbox",
    "layout",
    "remodel",
    "garden",
    "seacom",
    "deliverybox",
    "localsettings",
    "sendpost",
];

/// A `/word` no handler claimed. The reference prints nothing for a word it
/// does not know (docs/command-feedback-observations.json). Kuluu adds two
/// lines of its own: one for a retail command it has not built, and one that
/// points at the extension surface while the set owning the word is enabled.
fn retail_miss(surface: &CommandSurface, ctx: &SlashCtx) -> SlashOutcome {
    let word = ctx.cmd;
    if surface.id_for(word).is_some() {
        return if ctx.rest.is_empty() && BARE_COMMAND_ERRORS.contains(&word) {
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
fn emote_outcome(ctx: &SlashCtx, emote_id: u8, mode_arg: &str, param: u16) -> SlashOutcome {
    let mode = parse_emote_mode(mode_arg).unwrap_or(ffxi_proto::map::emote::mode::ALL);
    let (target_id, target_index) = emote_target(ctx);
    SlashOutcome::Command(AgentCommand::Emote {
        emote_id,
        mode,
        param,
        target_id,
        target_index,
    })
}

/// A bare `/wave`-style command: the word is a scraped emote name. `None` when
/// it isn't one (falls through to unknown-command).
fn parse_canned_emote(cmd: &str, rest: &str, ctx: &SlashCtx) -> Option<SlashOutcome> {
    use ffxi_proto::map::emote;
    let id = ffxi_vocab::emote_names::id_for_command(cmd)?;
    if emote::HELM_ONLY.contains(&id) || id == emote::BELL || id == emote::JOB {
        // HELM ids are server-initiated; Bell/Job have their own commands.
        return None;
    }
    Some(emote_outcome(ctx, id, rest, 0))
}

/// The same, reached through the install's alias group so a name LSB spells
/// differently still lands: `/nod` and `/yes` are both emote 7, but the enum
/// only calls it `Yes`.
fn canned_emote(surface: &CommandSurface, word: &str, ctx: &SlashCtx) -> Option<SlashOutcome> {
    // The scraped names match in any case; retail words do not.
    if word.bytes().any(|b| b.is_ascii_uppercase()) {
        return None;
    }
    std::iter::once(word)
        .chain(surface.alias_group(word))
        .find_map(|name| parse_canned_emote(name, ctx.rest, ctx))
}

/// The reference refuses `/jobemote` without a job word, and with a word
/// that names no job.
fn parse_jobemote(ctx: &SlashCtx) -> SlashOutcome {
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

fn resolve_job_id(arg: &str) -> Option<u16> {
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
fn parse_bell(ctx: &SlashCtx) -> SlashOutcome {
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
fn parse_bell_note(arg: &str) -> Option<u16> {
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

pub use kuluu_render::snapshot::system_chat_line;

/// A chat command with no text is a command error in the reference.
fn chat_or_error(c: &SlashCtx, kind: u8) -> SlashOutcome {
    if c.rest.is_empty() {
        command_error(c)
    } else {
        SlashOutcome::Command(AgentCommand::Chat {
            kind,
            text: c.rest.to_string(),
        })
    }
}

fn chat_channel_or_error(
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

fn parse_reqlogout(c: &SlashCtx, shutdown: bool) -> SlashOutcome {
    let label = if shutdown { "/shutdown" } else { "/logout" };
    let arg = c.rest.trim().to_ascii_lowercase();
    let kind = match (arg.as_str(), shutdown) {
        ("", false) => ReqLogoutKind::LogoutToggle,
        ("on", false) => ReqLogoutKind::LogoutOn,
        ("off", false) => ReqLogoutKind::LogoutOff,
        ("", true) => ReqLogoutKind::ShutdownToggle,
        ("on", true) => ReqLogoutKind::ShutdownOn,
        ("off", true) => ReqLogoutKind::ShutdownOff,
        (other, _) => {
            return extension_text(format!("{label}: usage `{label} [on|off]` (got `{other}`)"));
        }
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
    if arms && c.facts.in_event {
        return SlashOutcome::Feedback(CommandFeedback::game_message(
            MessageResource::Errors,
            error_message::NOT_AT_THIS_TIME,
        ));
    }
    // The reference's /logout handler sends its request only for a resting
    // player; typed while engaged it prints nothing and starts nothing. The
    // same refusal for /shutdown was not observed (kuluu-next-vtci).
    if arms && !shutdown && c.facts.attack_stance {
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

/// The reference sits for `/sit zzz`: an unrecognized word toggles.
fn parse_sit(rest: &str) -> SlashOutcome {
    SlashOutcome::SetSitStance(match rest.trim() {
        "on" => SitToggle::On,
        "off" => SitToggle::Off,
        _ => SitToggle::Toggle,
    })
}

/// The reference rests for `/heal zzz`: an unrecognized word toggles.
fn parse_heal(rest: &str) -> SlashOutcome {
    SlashOutcome::Command(AgentCommand::Heal {
        mode: match rest.trim() {
            "on" => HealMode::On,
            "off" => HealMode::Off,
            _ => HealMode::Toggle,
        },
    })
}

fn parse_pathto(
    rest: &str,
    entities: &[WireEntity],
    self_pos: WireVec3,
    current_target: Option<u32>,
    zone_id: Option<u16>,
    force: bool,
) -> SlashOutcome {
    let cmd_label = if force { "/pathtoforce" } else { "/pathto" };
    let trimmed = rest.trim();
    if trimmed.is_empty() {
        return extension_text(format!(
            "{cmd_label}: usage `{cmd_label} <x> <y> [z]` | `{cmd_label} <name>` | `{cmd_label} target`"
        ));
    }
    match parse_goto_target(
        trimmed,
        entities,
        self_pos,
        current_target,
        zone_id,
        cmd_label,
    ) {
        Ok(pos) => SlashOutcome::Command(AgentCommand::PathTo {
            x: pos.x,
            y: pos.y,
            z: pos.z,
            force,
        }),
        Err(msg) => extension_text(msg),
    }
}

fn parse_warp(
    rest: &str,
    entities: &[WireEntity],
    self_pos: WireVec3,
    current_target: Option<u32>,
    zone_id: Option<u16>,
) -> SlashOutcome {
    let trimmed = rest.trim();
    if trimmed.is_empty() {
        return extension_text(
            "/warp: usage `/warp <x> <y> [z]` | `/warp <name>` | `/warp target`".into(),
        );
    }
    match parse_goto_target(
        trimmed,
        entities,
        self_pos,
        current_target,
        zone_id,
        "/warp",
    ) {
        Ok(pos) => SlashOutcome::Command(AgentCommand::Move {
            x: pos.x,
            y: pos.y,
            z: pos.z,
            heading: self_heading(entities, self_pos),
        }),
        Err(msg) => extension_text(msg),
    }
}

fn parse_goto_target(
    trimmed: &str,
    entities: &[WireEntity],
    self_pos: WireVec3,
    current_target: Option<u32>,
    zone_id: Option<u16>,
    cmd_label: &str,
) -> Result<WireVec3, String> {
    if trimmed.eq_ignore_ascii_case("target") {
        let id = current_target.ok_or_else(|| format!("{cmd_label}: no target"))?;
        let ent = entities
            .iter()
            .find(|e| e.id == id)
            .ok_or_else(|| format!("{cmd_label}: target despawned"))?;
        return Ok(ent.pos);
    }
    let parts: Vec<&str> = trimmed.split_ascii_whitespace().collect();

    if (parts.len() == 2 || parts.len() == 3) && parts.iter().all(|p| p.parse::<f32>().is_ok()) {
        let v: Vec<f32> = parts.iter().map(|p| p.parse::<f32>().unwrap()).collect();
        if v.iter().any(|c| !c.is_finite()) {
            return Err(format!("{cmd_label}: coordinates must be finite numbers"));
        }
        let z = if v.len() == 3 { v[2] } else { self_pos.z };
        return Ok(WireVec3 {
            x: v[0],
            y: v[1],
            z,
        });
    }

    resolve_position_needle(trimmed, entities, self_pos, zone_id)
        .map(|(pos, _label)| pos)
        .ok_or_else(|| format!("{cmd_label}: no match for `{trimmed}` (try `/zones` or `/debug`)"))
}

fn self_heading(entities: &[WireEntity], self_pos: WireVec3) -> u8 {
    entities
        .iter()
        .find(|e| e.pos == self_pos)
        .map(|e| e.heading)
        .unwrap_or(0)
}

fn resolve_position_needle(
    needle: &str,
    entities: &[WireEntity],
    self_pos: WireVec3,
    zone_id: Option<u16>,
) -> Option<(WireVec3, String)> {
    if let Some(z) = zone_id {
        let lines = ffxi_zone::zone_lines_for(z);
        if !lines.is_empty() {
            let by_id = needle.parse::<u16>().ok().filter(|n| *n <= MAX_ZONE_ID);
            let needle_lower = needle.to_ascii_lowercase();
            let hit = lines.iter().find(|line| {
                if Some(line.to_zone) == by_id {
                    return true;
                }
                ffxi_zone::zone_name(line.to_zone)
                    .map(|n| n.to_ascii_lowercase().starts_with(&needle_lower))
                    .unwrap_or(false)
            });
            if let Some(line) = hit {
                let pos = WireVec3 {
                    x: line.from_pos[0],
                    y: line.from_pos[1],
                    z: line.from_pos[2],
                };
                let label = ffxi_zone::zone_name(line.to_zone)
                    .map(|n| format!("zone-line -> {n} ({})", line.to_zone))
                    .unwrap_or_else(|| format!("zone-line -> zone {}", line.to_zone));
                return Some((pos, label));
            }
        }
    }
    let ent = resolve_name(needle, entities, self_pos)?;
    let kind = kind_tag(ent.kind);
    let name = ent.name.as_deref().unwrap_or("?");
    Some((ent.pos, format!("{kind} {name}")))
}

fn parse_raw(
    rest: &str,
    entities: &[WireEntity],
    self_pos: WireVec3,
    current_target: Option<u32>,
) -> SlashOutcome {
    let mut parts = rest.trim().splitn(2, char::is_whitespace);
    let sub = parts.next().unwrap_or("").to_ascii_lowercase();
    let arg = parts.next().unwrap_or("").trim();
    match sub.as_str() {
        "attack" => match resolve_action_target(arg, entities, self_pos, current_target) {
            Some((id, idx)) => SlashOutcome::Command(AgentCommand::Action {
                target_id: id,
                target_index: idx,
                kind: ActionKind::Attack,
            }),
            None => extension_text("/raw attack: no target".into()),
        },
        "attackoff" => match current_target {
            Some(id) => match entities.iter().find(|e| e.id == id) {
                Some(ent) => SlashOutcome::Command(AgentCommand::Action {
                    target_id: ent.id,
                    target_index: ent.act_index,
                    kind: ActionKind::AttackOff,
                }),
                None => extension_text("/raw attackoff: target not in zone".into()),
            },
            None => extension_text("/raw attackoff: no target".into()),
        },
        "" => extension_text("/raw: usage `/raw attack|attackoff [target]`".into()),
        other => extension_text(format!("/raw: unknown subcommand `{other}`")),
    }
}

/// Split a retail command's arguments, honouring the double quotes that wrap a
/// name containing spaces.
fn split_command_args(rest: &str) -> Vec<String> {
    let mut args: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut open = false;
    let mut started = false;
    for ch in rest.chars() {
        match ch {
            ARG_QUOTE => {
                open = !open;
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
fn action_id(word: &str, by_name: fn(&str) -> Option<u16>) -> Option<u32> {
    word.parse::<u32>()
        .ok()
        .or_else(|| by_name(word).map(u32::from))
}

/// The party/alliance member in one of retail's eighteen `<pN>`/`<aNN>` slots.
fn party_slot_target(slot: usize, party: &[kuluu_snapshot::PartyMember]) -> Option<(u32, u16)> {
    let party_no = (slot / PARTY_SLOTS) as u8;
    party
        .iter()
        .filter(|m| m.party_no == party_no)
        .nth(slot % PARTY_SLOTS)
        .map(|m| (m.id, m.act_index))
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
        "<focust>" => {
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
        _ => match PARTY_TARGET_TOKENS.iter().position(|t| *t == lower) {
            Some(slot) => party_slot_target(slot, ctx.party)
                .ok_or_else(|| format!("{token}: nobody in that slot")),
            None if UNRESOLVED_TARGET_TOKENS.contains(&lower.as_str()) => {
                Err(format!("{token}: not supported yet"))
            }
            None => Err(format!("unknown target token `{token}`")),
        },
    }
}

/// `/focustarget`. The reference focuses a party member and refuses the
/// player and anyone outside the party (kuluu-next-f6s0.57). A bare command
/// with focus enabled clears it; a bare command with nothing to focus is a
/// command error.
fn focus_target_command(c: &SlashCtx) -> SlashOutcome {
    use crate::view_native::focus_target::{
        disabled_feedback, enabled_feedback, refused_feedback, FocusChange,
    };
    let arg = c.rest.trim();
    if arg.is_empty() && c.facts.focus_target.is_some() {
        return SlashOutcome::FocusTarget {
            change: Some(FocusChange::Clear),
            feedback: disabled_feedback(),
        };
    }
    let picked = if arg.is_empty() {
        c.current_target
    } else if arg.starts_with('<') {
        resolve_target_token(arg, c).ok().map(|(id, _)| id)
    } else {
        let needle = arg.to_ascii_lowercase();
        c.party
            .iter()
            .find(|m| {
                m.name
                    .as_deref()
                    .is_some_and(|n| n.to_ascii_lowercase().starts_with(&needle))
            })
            .map(|m| m.id)
            .or_else(|| resolve_name(arg, c.entities, c.self_pos).map(|e| e.id))
    };
    let Some(id) = picked else {
        return command_error(c);
    };
    let member = c
        .party
        .iter()
        .find(|m| m.id == id && Some(m.id) != c.self_char_id);
    let Some(member) = member else {
        return SlashOutcome::FocusTarget {
            change: None,
            feedback: refused_feedback(),
        };
    };
    let name = member
        .name
        .clone()
        .or_else(|| {
            c.entities
                .iter()
                .find(|e| e.id == id)
                .and_then(|e| e.name.clone())
        })
        .unwrap_or_default();
    SlashOutcome::FocusTarget {
        feedback: enabled_feedback(&name),
        change: Some(FocusChange::Set { id, name }),
    }
}

/// What an action command's target argument resolved to.
enum TargetArg {
    Resolved((u32, u16), usize),
    /// Retail's sub-target cursor takes it from here.
    Picker {
        narrow: Option<ffxi_vocab::valid_target::TargetFlags>,
        used: usize,
    },
}

/// Resolve the target argument of an action command. No argument, or a
/// sub-target token, hands the choice to retail's cursor; `<me>`, `<t>`,
/// `<bt>`, `<pet>`, party slots, a name, or a raw `id [index]` pair resolve
/// here and the action fires without the cursor.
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
        let lower = first.to_ascii_lowercase();
        if let Some((_, narrow)) = SUB_TARGET_TOKENS.iter().find(|(t, _)| *t == lower) {
            return Ok(TargetArg::Picker {
                narrow: narrow.map(ffxi_vocab::valid_target::TargetFlags),
                used: 1,
            });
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
        parse_cast(ctx)
    } else {
        command_error(ctx)
    }
}

/// A spell typed by number or by name. The install's names come first: they
/// keep the punctuation the player types ("Utsusemi: Ichi"), which the
/// built-in names drop.
fn spell_id(ctx: &SlashCtx, word: &str) -> Option<u32> {
    word.parse::<u32>()
        .ok()
        .or_else(|| {
            ctx.surface
                .spells()
                .and_then(|v| v.by_name(word))
                .map(|e| u32::from(e.id))
        })
        .or_else(|| action_id(word, ffxi_vocab::spell_names::id_for))
}

/// Every form the reference could not use printed the command error: no
/// spell, an unknown spell, and a target word that resolves to nobody.
fn parse_cast(ctx: &SlashCtx) -> SlashOutcome {
    let args = split_command_args(ctx.rest);
    let Some(spell_id) = args.first().and_then(|name| spell_id(ctx, name)) else {
        return command_error(ctx);
    };
    // The reference refuses a spell the player has not learned as it refuses
    // an unknown name, and sends nothing.
    if ctx
        .facts
        .spells_known
        .is_some_and(|known| !u16::try_from(spell_id).is_ok_and(|id| known.contains(&id)))
    {
        return command_error(ctx);
    }
    let ((target_id, target_index), used) = match resolve_command_target(&args[1..], ctx) {
        Ok(TargetArg::Resolved(pair, used)) => (pair, used),
        // A self-only spell typed with no target fires at the player without
        // the cursor: there is no other target for retail to ask about.
        Ok(TargetArg::Picker {
            narrow: None,
            used: 0,
        }) if u16::try_from(spell_id)
            .ok()
            .and_then(ffxi_vocab::valid_target::spell)
            .is_some_and(|f| f.is_self_only()) =>
        {
            match resolve_target_token(SELF_TARGET_TOKEN, ctx) {
                Ok(pair) => (pair, 0),
                Err(_) => return command_error(ctx),
            }
        }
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

/// Engaged by the reactor's goal, or by the battle target the server last
/// reported for the player.
fn in_battle(c: &SlashCtx) -> bool {
    self_in_battle(c.battle_target, c.self_char_id, c.entities)
}

/// The battle-only commands' gate: an engaged goal, or the player's own
/// entity carrying a battle target. The Abilities menu shares it so both
/// entry points refuse alike.
pub(crate) fn self_in_battle(
    battle_target: Option<u32>,
    self_char_id: Option<u32>,
    entities: &[WireEntity],
) -> bool {
    battle_target.is_some()
        || self_char_id
            .and_then(|id| entities.iter().find(|e| e.id == id))
            .is_some_and(|e| e.bt_target_id != 0)
}

/// Outside battle the reference answers every form, named skill or not,
/// with one refusal. The forms it refuses during battle are unobserved; they
/// take the command error the other action commands print.
fn parse_weaponskill(ctx: &SlashCtx) -> SlashOutcome {
    if !in_battle(ctx) {
        return SlashOutcome::Feedback(CommandFeedback::game_message(
            MessageResource::Errors,
            error_message::ONLY_DURING_BATTLE,
        ));
    }
    let args = split_command_args(ctx.rest);
    let Some(skill_id) = args
        .first()
        .and_then(|name| action_id(name, ffxi_vocab::weapon_skill_names::id_for))
    else {
        return command_error(ctx);
    };
    let ((target_id, target_index), _) = match resolve_command_target(&args[1..], ctx) {
        Ok(TargetArg::Resolved(pair, _)) => (pair, 0),
        Ok(TargetArg::Picker { narrow, .. }) => {
            return SlashOutcome::OpenSubTarget {
                action: kuluu_render::input_mode::SubTargetAction::WeaponSkill(
                    u16::try_from(skill_id).unwrap_or(u16::MAX),
                ),
                narrow,
            };
        }
        Err(_) => return command_error(ctx),
    };
    SlashOutcome::Command(AgentCommand::Action {
        target_id,
        target_index,
        kind: ActionKind::Weaponskill { skill_id },
    })
}

fn parse_attack(c: &SlashCtx) -> SlashOutcome {
    let engaged = c.facts.attack_stance || c.battle_target.is_some();
    if c.rest == "off" || (engaged && c.rest.is_empty()) {
        return SlashOutcome::Command(AgentCommand::Cancel);
    }
    if engaged && c.rest.eq_ignore_ascii_case("<stnpc>") {
        return SlashOutcome::OpenSubTarget {
            action: kuluu_render::input_mode::SubTargetAction::TypedAttack,
            narrow: Some(STNPC_FLAGS),
        };
    }
    let target = match c.rest {
        "on" => resolve_action_target("", c.entities, c.self_pos, c.current_target),
        token if token.starts_with('<') => resolve_target_token(token, c).ok(),
        name => resolve_action_target(name, c.entities, c.self_pos, c.current_target),
    };
    let Some((id, index)) = target else {
        return SILENT;
    };
    let Some(ent) = c.entities.iter().find(|e| e.id == id) else {
        return SILENT;
    };
    if let Some(rejection) =
        crate::view_native::engage::rejection(ent, c.self_pos, c.self_char_id, c.party)
    {
        return SlashOutcome::Feedback(rejection.feedback(ent));
    }
    let current_target_token = c.rest.eq_ignore_ascii_case("<t>");
    if engaged && current_target_token {
        return SlashOutcome::Command(AgentCommand::Action {
            target_id: id,
            target_index: index,
            kind: ActionKind::ChangeTarget,
        });
    }
    if current_target_token || c.rest == "on" {
        return SlashOutcome::AttackOnCurrentTarget { target_id: id };
    }
    SlashOutcome::Command(AgentCommand::Engage { target_id: id })
}

/// `/ra [target]` -- ranged attack (the Shoot action). Takes no id, only a
/// target (defaults to the current target).
fn parse_ranged_attack(ctx: &SlashCtx) -> SlashOutcome {
    let args = split_command_args(ctx.rest);
    // The reference refuses a bare `/shoot` with nothing selected.
    if args.is_empty() && ctx.current_target.is_none() {
        return command_error(ctx);
    }
    let ((target_id, target_index), _) = match resolve_command_target(&args, ctx) {
        Ok(TargetArg::Resolved(pair, _)) => (pair, 0),
        Ok(TargetArg::Picker { narrow, .. }) => {
            return SlashOutcome::OpenSubTarget {
                action: kuluu_render::input_mode::SubTargetAction::Ranged,
                narrow,
            };
        }
        Err(_) => return command_error(ctx),
    };
    SlashOutcome::Command(AgentCommand::Action {
        target_id,
        target_index,
        kind: ActionKind::Shoot,
    })
}

fn parse_job_ability(ctx: &SlashCtx) -> SlashOutcome {
    let args = split_command_args(ctx.rest);
    let Some(ability_id) = args
        .first()
        .and_then(|name| action_id(name, ffxi_vocab::ability_names::id_for))
    else {
        return command_error(ctx);
    };
    let ((target_id, target_index), _) = match resolve_command_target(&args[1..], ctx) {
        Ok(TargetArg::Resolved(pair, _)) => (pair, 0),
        // A self-only ability typed with no target fires at the player without
        // the cursor: there is no other target for retail to ask about
        // (vendor/server/sql/abilities.sql validTarget).
        Ok(TargetArg::Picker {
            narrow: None,
            used: 0,
        }) if u16::try_from(ability_id)
            .ok()
            .and_then(ffxi_vocab::valid_target::ability)
            .is_some_and(|f| f.is_self_only()) =>
        {
            match resolve_target_token(SELF_TARGET_TOKEN, ctx) {
                Ok(pair) => (pair, 0),
                Err(_) => return command_error(ctx),
            }
        }
        Ok(TargetArg::Picker { narrow, .. }) => {
            return SlashOutcome::OpenSubTarget {
                action: kuluu_render::input_mode::SubTargetAction::Ability(
                    u16::try_from(ability_id).unwrap_or(u16::MAX),
                ),
                narrow,
            };
        }
        Err(_) => return command_error(ctx),
    };
    SlashOutcome::Command(AgentCommand::Action {
        target_id,
        target_index,
        kind: ActionKind::JobAbility { ability_id },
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
const ERROR_EQUIPMENT_UNCHANGED: u16 = 142;

/// `/equip <slot> "<item>"`, as the reference answered it
/// (docs/equip-command-observations.json). An unknown slot word, or any
/// count of words other than two, is a command error. An item that is not
/// held, that is in the slot already, or that belongs to another slot prints
/// nothing. An item that no slot takes, or that the job cannot wear, prints
/// the refusal. Nothing but an accepted change sends a packet.
///
/// A slot word alone removes what is worn there and prints "Equipment
/// removed." (survey g2, artifacts/parity-survey-61fc). A slot that holds
/// nothing was not observed; Kuluu prints nothing and sends nothing.
fn parse_equip(ctx: &SlashCtx) -> SlashOutcome {
    let parts = split_command_args(ctx.rest);
    let (slot_word, name) = match parts.as_slice() {
        [slot_word] => (slot_word, None),
        [slot_word, name] => (slot_word, Some(name)),
        _ => return equip_command_error(ctx),
    };
    let Some(&(_, equip_slot)) = EQUIP_SLOT_WORDS
        .iter()
        .find(|(word, _)| word.eq_ignore_ascii_case(slot_word))
    else {
        return equip_command_error(ctx);
    };
    let Some(gear) = ctx.facts.gear else {
        return SILENT;
    };
    let Some(name) = name else {
        let worn = gear
            .equipped
            .get(usize::from(equip_slot))
            .copied()
            .flatten();
        if worn.is_none() {
            return SILENT;
        }
        // The server reads container index 0 as "take off", as the
        // Equipment menu sends it.
        return SlashOutcome::CommandWithFeedback {
            command: AgentCommand::Equip {
                container: 0,
                container_index: 0,
                equip_slot,
            },
            feedback: CommandFeedback::game_message(
                MessageResource::Notices,
                NOTICE_EQUIPMENT_REMOVED,
            ),
        };
    };
    let Some(item) = gear.inventory.iter().find(|item| {
        item.item_no != 0
            && (gear.item_names)(item.item_no)
                .iter()
                .any(|held| held.eq_ignore_ascii_case(name))
    }) else {
        return SILENT;
    };
    let refused = SlashOutcome::Feedback(CommandFeedback::game_message(
        MessageResource::Errors,
        ERROR_EQUIPMENT_UNCHANGED,
    ));
    let Some(info) = ffxi_vocab::equip_info::lookup(item.item_no) else {
        return refused;
    };
    if !ffxi_vocab::equip_info::fits_slot(&info, equip_slot) {
        return SILENT;
    }
    let held = kuluu_snapshot::EquippedRef {
        container: item.container,
        container_index: item.index,
    };
    if gear
        .equipped
        .get(usize::from(equip_slot))
        .copied()
        .flatten()
        == Some(held)
    {
        return SILENT;
    }
    // Without the job yet, the server decides.
    let job_known = gear.main_job != 0 && gear.main_level != 0;
    if job_known
        && (!ffxi_vocab::equip_info::fits_job(&info, gear.main_job) || info.level > gear.main_level)
    {
        return refused;
    }
    SlashOutcome::CommandWithFeedback {
        command: AgentCommand::Equip {
            container: item.container,
            container_index: item.index,
            equip_slot,
        },
        feedback: CommandFeedback::game_message(MessageResource::Notices, NOTICE_EQUIPMENT_CHANGED),
    }
}

/// Unlike the other commands, the reference echoes a failed `/equip` line
/// with the character name in place of `<me>`
/// (docs/equip-command-observations.json). Without a known name the line
/// stays as typed.
fn equip_command_error(ctx: &SlashCtx) -> SlashOutcome {
    let self_name = ctx
        .self_char_id
        .and_then(|id| ctx.entities.iter().find(|e| e.id == id))
        .and_then(|e| e.name.as_deref());
    let values = crate::view_native::text_input::text_tokens::TokenValues {
        self_name: self_name.map(str::to_owned),
        ..Default::default()
    };
    let echo = crate::view_native::text_input::text_tokens::expand(ctx.line, &values).0;
    SlashOutcome::Feedback(CommandFeedback::CommandError { echo })
}

fn parse_bank(rest: &str) -> SlashOutcome {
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

fn parse_endcutscene(rest: &str) -> SlashOutcome {
    let trimmed = rest.trim();
    if trimmed.is_empty() {
        return SlashOutcome::EndCutscene { event_num: None };
    }
    match trimmed.parse::<u16>() {
        Ok(n) => SlashOutcome::EndCutscene { event_num: Some(n) },
        Err(_) => extension_text(format!("/endcutscene: bad CSID `{trimmed}` (expected u16)")),
    }
}

fn parse_overlay(rest: &str) -> SlashOutcome {
    let trimmed = rest.trim();
    let (verb, arg) = match trimmed.split_once(char::is_whitespace) {
        Some((v, a)) => (v, a.trim()),
        None => (trimmed, ""),
    };
    let op = match verb.to_ascii_lowercase().as_str() {
        "" | "list" | "status" => OverlayOp::List,
        // A path is taken verbatim: overlay directories routinely contain
        // spaces, so splitting further would break more than it parsed.
        "add" if !arg.is_empty() => OverlayOp::Add(std::path::PathBuf::from(arg)),
        "add" => return extension_text("/overlay add: usage `add <dir>`".into()),
        "remove" | "rm" => match arg.parse::<usize>() {
            Ok(n) if n >= 1 => OverlayOp::Remove(n),
            _ => {
                return extension_text(format!(
                    "/overlay remove: want a 1-based index, got `{arg}`"
                ))
            }
        },
        "clear" | "off" => OverlayOp::Clear,
        "reset" | "auto" => OverlayOp::Reset,
        other => {
            return extension_text(format!(
                "/overlay: unknown `{other}` -- try list|add <dir>|remove <n>|clear|reset"
            ))
        }
    };
    SlashOutcome::Overlay(op)
}

fn parse_actordiag(rest: &str) -> SlashOutcome {
    match rest.trim().to_ascii_lowercase().as_str() {
        "" | "self" => SlashOutcome::ActorDiag { use_target: false },
        "t" | "target" => SlashOutcome::ActorDiag { use_target: true },
        other => extension_text(format!(
            "/actordiag: unknown `{other}` -- usage: /actordiag [target]"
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

fn parse_zones(zone_id: Option<u16>) -> SlashOutcome {
    let Some(z) = zone_id else {
        return extension_text("/zones: not in a zone yet".into());
    };
    let lines = ffxi_zone::zone_lines_for(z);
    if lines.is_empty() {
        return extension_text(format!(
            "/zones: no zone-lines from zone {z} (instance / GM zone?)"
        ));
    }
    let mut msg = format!(
        "/zones from {} ({z}):",
        ffxi_zone::zone_name(z).unwrap_or("?")
    );
    for line in lines {
        let to_name = ffxi_zone::zone_name(line.to_zone).unwrap_or("?");
        msg.push_str(&format!(
            "\n  -> {} ({}) at ({:.0}, {:.0}, {:.0})",
            to_name, line.to_zone, line.from_pos[0], line.from_pos[1], line.from_pos[2],
        ));
    }
    extension_text(msg)
}

fn parse_debug(
    rest: &str,
    entities: &[WireEntity],
    self_pos: WireVec3,
    current_target: Option<u32>,
) -> SlashOutcome {
    let trimmed = rest.trim();
    let lower = trimmed.to_ascii_lowercase();
    match lower.as_str() {
        "heights" | "h" => SlashOutcome::DebugHeights,
        "" => extension_text(render_debug_nearby(entities, self_pos, current_target)),

        _ => extension_text(render_debug_entity(trimmed, entities, self_pos)),
    }
}

fn look_tag(look: Option<&kuluu_snapshot::EntityLook>) -> &'static str {
    use kuluu_snapshot::EntityLook;
    match look {
        None => "--",
        Some(EntityLook::Standard { .. }) => "std",
        Some(EntityLook::Appearance { .. }) => "appearance",
        Some(EntityLook::InitializedAppearance { .. }) => "initialized",
        Some(EntityLook::Equipped { .. }) => "eq",
        Some(EntityLook::Door { .. }) => "door",
        Some(EntityLook::Transport { .. }) => "tx",
    }
}

fn kind_tag(kind: kuluu_snapshot::EntityKind) -> &'static str {
    use kuluu_snapshot::EntityKind;
    match kind {
        EntityKind::Pc => "pc",
        EntityKind::Npc => "npc",
        EntityKind::Mob => "mob",
        EntityKind::Pet => "pet",
        EntityKind::Other => "?",
    }
}

fn render_debug_nearby(
    entities: &[WireEntity],
    self_pos: WireVec3,
    current_target: Option<u32>,
) -> String {
    let mut out = String::new();

    match current_target.and_then(|id| entities.iter().find(|e| e.id == id)) {
        Some(t) => {
            let name = t.name.as_deref().unwrap_or("?");
            let d = sq_dist(t.pos, self_pos).sqrt();
            let hp = t
                .hp_pct
                .map(|p| format!("{p}%"))
                .unwrap_or_else(|| "?".into());
            out.push_str(&format!(
                "target: id={} idx={} {} {} dist={:.1}y hp={} look={}",
                t.id,
                t.act_index,
                kind_tag(t.kind),
                name,
                d,
                hp,
                look_tag(t.look.as_ref()),
            ));
        }
        None => out.push_str("target: none"),
    }
    out.push('\n');

    out.push_str("nearby (top 10 by dist):");
    let nearby = nearby_entities(entities, self_pos, 10);
    if nearby.is_empty() {
        out.push_str(" (none)");
        return out;
    }
    for (e, sq) in nearby {
        let d = sq.sqrt();
        let name = e.name.as_deref().unwrap_or("?");
        let hp = e
            .hp_pct
            .map(|p| format!("{p}%"))
            .unwrap_or_else(|| "?".into());
        let self_tag = if e.pos == self_pos { " (self)" } else { "" };
        out.push('\n');
        out.push_str(&format!(
            "  id={} idx={} {} dist={:.1}y hp={} look={} {}{}",
            e.id,
            e.act_index,
            kind_tag(e.kind),
            d,
            hp,
            look_tag(e.look.as_ref()),
            name,
            self_tag,
        ));
    }
    out
}

/// Renders one wire entity for /debug. `n/a` means no General-block update
/// has carried the name-visibility byte yet (it rides UPDATE_HP).
fn render_debug_entity(arg: &str, entities: &[WireEntity], self_pos: WireVec3) -> String {
    let ent: Option<&WireEntity> = if let Ok(id) = arg.parse::<u32>() {
        entities.iter().find(|e| e.id == id).or_else(|| {
            u16::try_from(id)
                .ok()
                .and_then(|idx| entities.iter().find(|e| e.act_index == idx))
        })
    } else {
        resolve_name(arg, entities, self_pos)
    };
    let Some(e) = ent else {
        return format!("/debug: no entity `{arg}`");
    };
    let d = sq_dist(e.pos, self_pos).sqrt();
    let name = e.name.as_deref().unwrap_or("?");
    let hp = e
        .hp_pct
        .map(|p| format!("{p}%"))
        .unwrap_or_else(|| "?".into());
    let mut s = String::new();
    s.push_str(&format!("/debug [{name}] id={} idx={}", e.id, e.act_index));
    s.push('\n');
    s.push_str(&format!(
        "  kind={} hp={} dist={:.2}y heading={} speed={}/{}",
        kind_tag(e.kind),
        hp,
        d,
        e.heading,
        e.speed,
        e.speed_base,
    ));
    s.push('\n');
    s.push_str(&format!(
        "  pos=({:.2}, {:.2}, {:.2})",
        e.pos.x, e.pos.y, e.pos.z
    ));
    s.push('\n');
    s.push_str(&format!(
        "  bt_target={} claim={}",
        e.bt_target_id, e.claim_id
    ));
    s.push('\n');
    s.push_str(&format!("  look_tag={}", look_tag(e.look.as_ref())));
    use kuluu_snapshot::EntityLook;
    match &e.look {
        None => s.push_str(" (none decoded -- no look-bearing tick yet)"),
        Some(EntityLook::Standard { modelid })
        | Some(EntityLook::Appearance { modelid })
        | Some(EntityLook::InitializedAppearance { modelid }) => {
            s.push_str(&format!(" modelid={modelid} (0x{modelid:04X})"));
        }
        Some(EntityLook::Equipped {
            face,
            race,
            head,
            body,
            hands,
            legs,
            feet,
            main,
            sub,
            ranged,
        }) => {
            s.push('\n');
            s.push_str(&format!(
                "  race={race} face={face} head=0x{head:04X} body=0x{body:04X} hands=0x{hands:04X}"
            ));
            s.push('\n');
            s.push_str(&format!(
                "  legs=0x{legs:04X} feet=0x{feet:04X} main=0x{main:04X} sub=0x{sub:04X} ranged=0x{ranged:04X}"
            ));
        }
        Some(EntityLook::Door { size, .. }) => s.push_str(&format!(" door size={size}")),
        Some(EntityLook::Transport { size, .. }) => s.push_str(&format!(" transport size={size}")),
    }
    let namevis = e
        .name_vis
        .map_or_else(|| "n/a".to_string(), |v| v.to_string());
    s.push('\n');
    s.push_str(&format!(
        "  anim={} animsub={} status={} namevis={namevis}{}",
        e.animation,
        e.animationsub,
        e.status,
        if e.animationsub != 0 { "  EFFECT" } else { "" }
    ));
    s
}

fn nearby_entities(
    entities: &[WireEntity],
    from: WireVec3,
    limit: usize,
) -> Vec<(&WireEntity, f32)> {
    let mut scored: Vec<(&WireEntity, f32)> =
        entities.iter().map(|e| (e, sq_dist(e.pos, from))).collect();
    scored.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
    scored.truncate(limit);
    scored
}

fn parse_weather(rest: &str) -> SlashOutcome {
    use kuluu_snapshot::Weather;
    let arg = rest.trim();
    if arg.is_empty() {
        return extension_text(
            "/weather: usage `/weather <id|name>` -- 0..=19, or names like \
             none, sunshine, clouds, fog, rain, snow, thunderstorms, sand_storm, \
             auroras, gloom, darkness (see vendor/server/data/enums/weather.yaml)"
                .into(),
        );
    }
    if let Ok(n) = arg.parse::<u16>() {
        if n > 19 {
            return extension_text(format!("/weather: id {n} out of range (0..=19)"));
        }
        return SlashOutcome::SetWeatherClient(Weather::from_lsb(n));
    }
    let key: String = arg
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '_' && *c != '-')
        .flat_map(char::to_lowercase)
        .collect();
    let w = match key.as_str() {
        "none" | "clear" | "off" => Weather::None,
        "sunshine" | "sun" | "sunny" => Weather::Sunshine,
        "clouds" | "cloudy" | "cloud" => Weather::Clouds,
        "fog" | "foggy" => Weather::Fog,
        "hotspell" => Weather::HotSpell,
        "heatwave" => Weather::HeatWave,
        "rain" | "rainy" => Weather::Rain,
        "squall" => Weather::Squall,
        "duststorm" | "dust" => Weather::DustStorm,
        "sandstorm" | "sand" => Weather::SandStorm,
        "wind" | "windy" => Weather::Wind,
        "gales" | "gale" => Weather::Gales,
        "snow" | "snowy" => Weather::Snow,
        "blizzards" | "blizzard" => Weather::Blizzards,
        "thunder" => Weather::Thunder,
        "thunderstorms" | "thunderstorm" | "storm" => Weather::Thunderstorms,
        "auroras" | "aurora" => Weather::Auroras,
        "stellarglare" | "stellar" => Weather::StellarGlare,
        "gloom" => Weather::Gloom,
        "darkness" | "dark" => Weather::Darkness,
        // The four-char `weat/<tag>` DAT names, which is what the zone tree and
        // every log line actually call these. Resolved from the id table rather
        // than a second hand-written list, so the two cannot drift.
        _ => match key.as_bytes().try_into().ok().and_then(|tag: [u8; 4]| {
            (0u16..=19).find(|&n| ffxi_dat::weather::weather_type_id(n) == tag)
        }) {
            Some(n) => Weather::from_lsb(n),
            None => {
                return extension_text(format!(
                    "/weather: unknown weather `{arg}` (try a number 0..=19, a name like \
                     `rain`, or a DAT tag like `clod`)"
                ));
            }
        },
    };
    SlashOutcome::SetWeatherClient(w)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZoneLineOp {
    Status,
    Set(kuluu_render::ZoneLineDisplay),
    Toggle,
}

fn parse_zoneline(rest: &str) -> SlashOutcome {
    use kuluu_render::ZoneLineDisplay;
    let op = match rest.trim().to_ascii_lowercase().as_str() {
        "" => ZoneLineOp::Status,
        "toggle" => ZoneLineOp::Toggle,
        "off" | "hide" | "none" => ZoneLineOp::Set(ZoneLineDisplay::Off),
        "pillar" | "column" | "on" => ZoneLineOp::Set(ZoneLineDisplay::Pillar),
        "gate" | "box" | "footprint" => ZoneLineOp::Set(ZoneLineDisplay::Gate),
        other => {
            return extension_text(format!(
                "/zoneline: unknown mode `{other}` (use off | pillar | gate | toggle)"
            ));
        }
    };
    SlashOutcome::SetZoneLines(op)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LightsOp {
    Status,

    Enable(Option<bool>),

    Shadowed(u32),

    Flicker(Option<bool>),
}

fn parse_lights(rest: &str) -> SlashOutcome {
    let trimmed = rest.trim();
    if trimmed.is_empty() {
        return SlashOutcome::SetLights(LightsOp::Status);
    }
    let mut parts = trimmed.split_ascii_whitespace();
    let verb = parts.next().unwrap_or("").to_ascii_lowercase();
    let arg = parts.next().unwrap_or("");

    let toggle = |a: &str| -> Result<Option<bool>, ()> {
        match a.to_ascii_lowercase().as_str() {
            "" | "toggle" => Ok(None),
            "on" | "true" | "1" => Ok(Some(true)),
            "off" | "false" | "0" => Ok(Some(false)),
            _ => Err(()),
        }
    };

    match verb.as_str() {
        "on" | "off" | "toggle" => match toggle(&verb) {
            Ok(v) => SlashOutcome::SetLights(LightsOp::Enable(v)),
            Err(()) => unreachable!(),
        },
        "shadowed" | "shadows" => match arg.parse::<u32>() {
            Ok(v) => SlashOutcome::SetLights(LightsOp::Shadowed(v)),
            Err(_) => extension_text(format!("/lights shadowed: bad value `{arg}`")),
        },
        "flicker" => match toggle(arg) {
            Ok(v) => SlashOutcome::SetLights(LightsOp::Flicker(v)),
            Err(()) => extension_text(format!("/lights flicker: bad value `{arg}`")),
        },
        other => extension_text(format!(
            "/lights: unknown `{other}` (use on|off|shadowed N|flicker on|off)"
        )),
    }
}

fn parse_devhud(rest: &str) -> SlashOutcome {
    let arg = rest.trim().to_ascii_lowercase();
    let setting = match arg.as_str() {
        "" | "toggle" => None,
        "on" | "true" | "1" => Some(true),
        "off" | "false" | "0" => Some(false),
        other => {
            return extension_text(format!("/devhud: bad arg `{other}` (use on|off|toggle)"));
        }
    };
    SlashOutcome::SetDevHud(setting)
}

fn parse_debugchat(rest: &str) -> SlashOutcome {
    let arg = rest.trim().to_ascii_lowercase();
    let setting = match arg.as_str() {
        "" | "toggle" => None,
        "on" | "true" | "1" => Some(true),
        "off" | "false" | "0" => Some(false),
        other => {
            return extension_text(format!("/debugchat: bad arg `{other}` (use on|off|toggle)"));
        }
    };
    SlashOutcome::SetDebugChat(setting)
}

fn parse_noclip(rest: &str) -> SlashOutcome {
    let arg = rest.trim().to_ascii_lowercase();
    let setting = match arg.as_str() {
        "" | "toggle" => None,
        "on" | "true" | "1" => Some(true),
        "off" | "false" | "0" => Some(false),
        other => {
            return extension_text(format!("/noclip: bad arg `{other}` (use on|off|toggle)"));
        }
    };
    SlashOutcome::SetNoClip(setting)
}

fn parse_netstat(rest: &str) -> SlashOutcome {
    let arg = rest.trim().to_ascii_lowercase();
    let setting = match arg.as_str() {
        "" | "toggle" => None,
        "on" | "true" | "1" => Some(true),
        "off" | "false" | "0" => Some(false),
        other => {
            return extension_text(format!("/netstat: bad arg `{other}` (use on|off|toggle)"));
        }
    };
    SlashOutcome::SetNetStatus(setting)
}

fn parse_clock(rest: &str) -> SlashOutcome {
    let arg = rest.trim().to_ascii_lowercase();
    let setting = match arg.as_str() {
        "" | "toggle" => None,
        "on" | "show" => Some(true),
        "off" | "hide" => Some(false),
        other => {
            return extension_text(format!("/clock: bad arg `{other}` (use show|hide|toggle)"));
        }
    };
    SlashOutcome::SetVanaClock(setting)
}

fn parse_renderscale(rest: &str) -> SlashOutcome {
    let a = rest.trim();
    if a.is_empty() {
        return SlashOutcome::SetRenderScale(None);
    }
    let raw = a.trim_end_matches('%').trim();
    match raw.parse::<f32>() {
        Ok(mut v) if v.is_finite() => {
            let entered_as_percent = v > 4.0;
            if entered_as_percent {
                v /= 100.0;
            }
            if (0.25..=2.0).contains(&v) {
                SlashOutcome::SetRenderScale(Some(v))
            } else {
                extension_text(format!(
                    "/renderscale: {:.0}% out of range (25-200%)",
                    v * 100.0
                ))
            }
        }
        _ => extension_text(format!(
            "/renderscale: bad value `{a}` (e.g. 75, 75%, 0.75, 1.0, 200)"
        )),
    }
}

fn parse_minimap(rest: &str) -> SlashOutcome {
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

fn parse_zonegeom(rest: &str) -> SlashOutcome {
    use kuluu_render::dat_mzb::{CameraCollisionSource, ZoneGeomMode};
    let arg = rest.trim().to_ascii_lowercase();
    let mut tokens = arg.split_whitespace();
    let first = tokens.next().unwrap_or("");

    if matches!(first, "source" | "src" | "camsrc" | "camsource") {
        let src = match tokens.next().unwrap_or("") {
            "" | "toggle" => None,
            "mzb" => Some(CameraCollisionSource::Mzb),
            "mmb" => Some(CameraCollisionSource::Mmb),
            "both" => Some(CameraCollisionSource::Both),
            other => {
                return extension_text(format!(
                    "/zonegeom source: bad arg `{other}` (use mzb|mmb|both|toggle)"
                ));
            }
        };
        return SlashOutcome::SetCameraCollisionSource(src);
    }

    let setting = match first {
        "" | "toggle" => None,
        "off" | "false" | "0" => Some(ZoneGeomMode::Off),
        "collision" | "coll" => Some(ZoneGeomMode::Collision),
        "all" | "on" | "true" | "1" => Some(ZoneGeomMode::All),
        "camera" | "cam" => Some(ZoneGeomMode::Camera),
        other => {
            return extension_text(format!(
                "/zonegeom: bad arg `{other}` (use off|collision|all|camera|source|toggle)"
            ));
        }
    };
    SlashOutcome::SetZoneGeom(setting)
}

fn parse_drawdistance(rest: &str) -> SlashOutcome {
    let mut parts = rest.split_whitespace();
    let sub = parts.next().unwrap_or("").to_ascii_lowercase();
    if sub.is_empty() {
        return SlashOutcome::SetDrawDistance(DrawDistanceOp::Show);
    }
    let value_str = parts.next().unwrap_or("");
    let value: f32 = match value_str.parse() {
        Ok(v) if v > 0.0 => v,
        _ => {
            return extension_text(format!(
                "/drawdistance: bad value `{value_str}` (expected positive number)"
            ));
        }
    };
    match sub.as_str() {
        "setworld" | "world" => SlashOutcome::SetDrawDistance(DrawDistanceOp::SetWorld(value)),
        "setmob" | "mob" => SlashOutcome::SetDrawDistance(DrawDistanceOp::SetMob(value)),
        other => extension_text(format!(
            "/drawdistance: unknown sub `{other}` (use setworld | setmob)"
        )),
    }
}

fn parse_capture(rest: &str) -> SlashOutcome {
    let arg = rest.split_whitespace().next();
    match arg.map(str::to_ascii_lowercase).as_deref() {
        None | Some("toggle") => SlashOutcome::SetCaptureMode(None),
        Some("on") | Some("1") | Some("true") => SlashOutcome::SetCaptureMode(Some(true)),
        Some("off") | Some("0") | Some("false") => SlashOutcome::SetCaptureMode(Some(false)),
        Some(other) => extension_text(format!(
            "/capture: unknown arg `{other}` (use `on`, `off`, or `toggle`)"
        )),
    }
}

fn parse_screenshot(rest: &str) -> SlashOutcome {
    let trimmed = rest.trim();
    if trimmed.is_empty() {
        SlashOutcome::Screenshot { path: None }
    } else {
        SlashOutcome::Screenshot {
            path: Some(trimmed.to_string()),
        }
    }
}

fn parse_fps(rest: &str) -> SlashOutcome {
    let mut parts = rest.split_whitespace();
    let Some(arg) = parts.next() else {
        return extension_text("/fps: usage `/fps <max>` (0 or `off` disables the cap)".into());
    };
    if arg.eq_ignore_ascii_case("off") {
        return SlashOutcome::SetTargetFps(None);
    }
    match arg.parse::<u32>() {
        Ok(0) => SlashOutcome::SetTargetFps(None),
        Ok(n) => SlashOutcome::SetTargetFps(Some(n)),
        Err(_) => extension_text(format!(
            "/fps: `{arg}` is not a number (use `/fps <max>` or `/fps off`)"
        )),
    }
}

fn parse_look(
    rest: &str,
    entities: &[WireEntity],
    self_pos: WireVec3,
    current_target: Option<u32>,
) -> SlashOutcome {
    use kuluu_snapshot::EntityLook;

    let ent: Option<&WireEntity> = if rest.is_empty() {
        current_target.and_then(|id| entities.iter().find(|e| e.id == id))
    } else if let Ok(idx) = rest.parse::<u16>() {
        entities.iter().find(|e| e.act_index == idx)
    } else {
        resolve_name(rest, entities, self_pos)
    };

    let Some(ent) = ent else {
        return extension_text(if rest.is_empty() {
            "/look: no target".into()
        } else {
            format!("/look: no entity '{rest}'")
        });
    };

    let name = ent.name.as_deref().unwrap_or("?");
    let body = match &ent.look {
        None => {
            "look: none decoded yet (entity hasn't sent a CHAR_NPC look-bearing tick)".to_string()
        }
        Some(EntityLook::Standard { modelid }) => {
            format!("look: STANDARD modelid={modelid} (0x{modelid:04X})")
        }
        Some(EntityLook::Appearance { modelid }) => format!("look: APPEARANCE modelid={modelid}"),
        Some(EntityLook::InitializedAppearance { modelid }) => {
            format!("look: INITIALIZED APPEARANCE modelid={modelid}")
        }
        Some(EntityLook::Equipped {
            face,
            race,
            head,
            body,
            hands,
            legs,
            feet,
            main,
            sub,
            ranged,
        }) => format!(
            "look: EQUIPPED race={race} face={face} head=0x{head:04X} body=0x{body:04X} \
             hands=0x{hands:04X} legs=0x{legs:04X} feet=0x{feet:04X} \
             main=0x{main:04X} sub=0x{sub:04X} ranged=0x{ranged:04X}"
        ),
        Some(EntityLook::Door { size, .. }) => format!("look: DOOR (size={size})"),
        Some(EntityLook::Transport { size, .. }) => format!("look: TRANSPORT (size={size})"),
    };
    extension_text(format!("/look [{name}] {body}"))
}

fn parse_load_mmb(rest: &str, self_pos: WireVec3) -> SlashOutcome {
    let mut parts = rest.split_whitespace();
    let file_str = parts.next().unwrap_or("");
    let chunk_str = parts.next().unwrap_or("");
    if file_str.is_empty() || chunk_str.is_empty() {
        return extension_text("/load_mmb: usage `/load_mmb <file_id> <chunk_idx>`".into());
    }
    let file_id: u32 = match file_str.parse() {
        Ok(n) => n,
        Err(_) => {
            return extension_text(format!("/load_mmb: bad file_id `{file_str}`"));
        }
    };
    let chunk_idx: usize = match chunk_str.parse() {
        Ok(n) => n,
        Err(_) => {
            return extension_text(format!("/load_mmb: bad chunk_idx `{chunk_str}`"));
        }
    };
    SlashOutcome::LoadMmb {
        file_id,
        chunk_idx,
        world_pos: self_pos,
        entity_id: None,
    }
}

fn parse_load_mmb_on(rest: &str) -> SlashOutcome {
    let mut parts = rest.split_whitespace();
    let entity_str = parts.next().unwrap_or("");
    let file_str = parts.next().unwrap_or("");
    let chunk_str = parts.next().unwrap_or("");
    if entity_str.is_empty() || file_str.is_empty() || chunk_str.is_empty() {
        return extension_text(
            "/load_mmb_on: usage `/load_mmb_on <entity_id> <file_id> <chunk_idx>`".into(),
        );
    }
    let entity_id: u32 = match entity_str.parse() {
        Ok(n) => n,
        Err(_) => {
            return extension_text(format!("/load_mmb_on: bad entity_id `{entity_str}`"));
        }
    };
    let file_id: u32 = match file_str.parse() {
        Ok(n) => n,
        Err(_) => {
            return extension_text(format!("/load_mmb_on: bad file_id `{file_str}`"));
        }
    };
    let chunk_idx: usize = match chunk_str.parse() {
        Ok(n) => n,
        Err(_) => {
            return extension_text(format!("/load_mmb_on: bad chunk_idx `{chunk_str}`"));
        }
    };
    SlashOutcome::LoadMmb {
        file_id,
        chunk_idx,

        world_pos: WireVec3 {
            x: 0.0,
            y: 0.0,
            z: 0.0,
        },
        entity_id: Some(entity_id),
    }
}

fn parse_load_mzb(rest: &str, self_pos: WireVec3) -> SlashOutcome {
    let mut parts = rest.split_whitespace();
    let file_str = parts.next().unwrap_or("");
    if file_str.is_empty() {
        return extension_text("/load_mzb: usage `/load_mzb <file_id> [chunk_idx]`".into());
    }
    let file_id: u32 = match file_str.parse() {
        Ok(n) => n,
        Err(_) => {
            return extension_text(format!("/load_mzb: bad file_id `{file_str}`"));
        }
    };
    let chunk_idx = match parts.next() {
        None => None,
        Some(s) => match s.parse::<usize>() {
            Ok(n) => Some(n),
            Err(_) => {
                return extension_text(format!("/load_mzb: bad chunk_idx `{s}`"));
            }
        },
    };
    SlashOutcome::LoadMzb {
        file_id,
        chunk_idx,
        world_pos: self_pos,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubAreaOp {
    List,
    Load(u32),
    /// Whichever sub-area's trigger volume holds the player right now.
    Here,
}

fn parse_sub_area(rest: &str, self_pos: WireVec3) -> SlashOutcome {
    let arg = rest.trim();
    let op = match arg {
        "" => SubAreaOp::List,
        "here" => SubAreaOp::Here,
        _ => match parse_u32_auto_radix(arg) {
            Some(id) => SubAreaOp::Load(id),
            None => {
                return extension_text(format!(
                    "/subarea: bad sub-area id `{arg}` -- usage `/subarea [<sub_area_id>|here]`"
                ))
            }
        },
    };
    SlashOutcome::SubArea { op, self_pos }
}

/// Sub-area ids are quoted in hex by every upstream reference
/// (research/xi-tools/docs/zone/subareas.md), so `/subarea 0x1CE` has to work as well
/// as `/subarea 462`.
fn parse_u32_auto_radix(s: &str) -> Option<u32> {
    match s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        Some(hex) => u32::from_str_radix(hex, 16).ok(),
        None => s.parse().ok(),
    }
}

fn parse_navmesh(rest: &str) -> SlashOutcome {
    match rest.trim().to_ascii_lowercase().as_str() {
        "" => SlashOutcome::ToggleNavmesh(None),
        "on" => SlashOutcome::ToggleNavmesh(Some(true)),
        "off" => SlashOutcome::ToggleNavmesh(Some(false)),
        other => extension_text(format!(
            "/navmesh: usage `/navmesh [on|off]` (got `{other}`)"
        )),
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

/// The reference refuses `/tell` without a name and without text.
fn parse_tell(c: &SlashCtx) -> SlashOutcome {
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

fn resolve_target_or_current(
    name: &str,
    entities: &[WireEntity],
    self_pos: WireVec3,
    current_target: Option<u32>,
) -> Option<u32> {
    if name.is_empty() {
        current_target
    } else {
        resolve_name(name, entities, self_pos).map(|e| e.id)
    }
}

/// What a check's target argument names.
enum CheckArg {
    Entity(u32, u16),
    /// A sub-target token with no pick yet, and its filter.
    Hold(Option<ffxi_vocab::valid_target::TargetFlags>),
}

/// A check's target: `<t>`, `<me>` and the other target tokens resolve to an
/// entity, as an action's target argument does; anything else is a name.
/// `<st>` and its narrowed forms resolve to the held line's pick, or ask for
/// one: the reference keeps `/check <st>` for its sub-target cursor.
fn check_target(c: &SlashCtx) -> Option<CheckArg> {
    let arg = c.rest.trim();
    if arg.starts_with(TARGET_TOKEN_OPEN) && arg.ends_with(TARGET_TOKEN_CLOSE) {
        let lower = arg.to_ascii_lowercase();
        if let Some((_, narrow)) = SUB_TARGET_TOKENS.iter().find(|(t, _)| *t == lower) {
            let Some(id) = c.facts.sub_target_pick else {
                return Some(CheckArg::Hold(
                    narrow.map(ffxi_vocab::valid_target::TargetFlags),
                ));
            };
            let ent = c.entities.iter().find(|e| e.id == id)?;
            return Some(CheckArg::Entity(ent.id, ent.act_index));
        }
        return resolve_target_token(arg, c)
            .ok()
            .map(|(id, idx)| CheckArg::Entity(id, idx));
    }
    let picked = resolve_action_target(arg, c.entities, c.self_pos, c.current_target);
    // /checkparam with nobody selected reads the player's own parameters.
    if picked.is_none() && arg.is_empty() && c.cmd == "checkparam" {
        return resolve_target_token(SELF_TARGET_TOKEN, c)
            .ok()
            .map(|(id, idx)| CheckArg::Entity(id, idx));
    }
    picked.map(|(id, idx)| CheckArg::Entity(id, idx))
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

fn cycle_kind_filtered(
    entities: &[WireEntity],
    self_pos: WireVec3,
    current: Option<u32>,
    kinds: &[kuluu_snapshot::EntityKind],
    reverse: bool,
) -> Option<u32> {
    let mut pool: Vec<&WireEntity> = entities
        .iter()
        .filter(|e| kinds.contains(&e.kind))
        .collect();
    pool.sort_by(|a, b| {
        let da = sq_dist(a.pos, self_pos);
        let db = sq_dist(b.pos, self_pos);
        da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
    });
    if pool.is_empty() {
        return None;
    }
    match current.and_then(|id| pool.iter().position(|e| e.id == id)) {
        Some(idx) => {
            let n = pool.len();
            let next = if reverse {
                (idx + n - 1) % n
            } else {
                (idx + 1) % n
            };
            Some(pool[next].id)
        }
        None => Some(pool[0].id),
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
                SlashOutcome::Feedback(CommandFeedback::ExtensionText(_))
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

    fn parse_with_registry(buffer: &str, registry: &SlashCommandRegistry) -> SlashOutcome {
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
        let registry = app.world().resource::<SlashCommandRegistry>();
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
        let without = SlashCommandRegistry::default();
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
        ] {
            assert!(
                matches!(
                    parse_with_registry(line, registry),
                    SlashOutcome::Feedback(CommandFeedback::CommandError { echo }) if echo == line
                ),
                "{line}"
            );
        }
        assert!(matches!(
            parse_with_registry("/seacomup", registry),
            SlashOutcome::CommandWithFeedback {
                command: AgentCommand::RegisterSearchComment,
                feedback: CommandFeedback::GameMessage {
                    resource: MessageResource::Notices,
                    index: SEARCH_COMMENT_REGISTERED,
                    ..
                },
            }
        ));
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

    fn parse_equipping_as(line: &str, main_job: u8, main_level: u8) -> SlashOutcome {
        let held = |index: u8, item_no: u16| kuluu_snapshot::InventoryItem {
            container: 0,
            index,
            item_no,
            quantity: 1,
            locked: false,
            unselectable: false,
            charges_remaining: None,
            next_use_vana_ts: None,
            use_delay_end_vana_ts: None,
            ready: None,
            bazaar_price: 0,
        };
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
        let entities = vec![ent(1, "Self", EntityKind::Pc, 0.0, 0.0)];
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
                gear: Some(GearFacts {
                    inventory: &inventory,
                    equipped: &equipped,
                    main_job,
                    main_level,
                    item_names: &item_names,
                }),
                ..Default::default()
            },
        )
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
                ..Default::default()
            },
        )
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
            "/equipset 1",
            "/equipset 1 echo",
            "/lockstyleset zzz",
            "/lockstyleset 1",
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
        for line in [
            "/returntrust all",
            "/returnfaith all",
            "/macro book 1",
            "/macro book 41",
            "/macro set 2",
            "/macro set 11",
        ] {
            let out = parse_knowing(line, None);
            assert!(is_silent(&out), "{line}: {out:?}");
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

    /// A player riding is refused before any request.
    #[test]
    fn mount_while_mounted_is_refused() {
        let entities = vec![ent(1, "Self", EntityKind::Pc, 0.0, 0.0)];
        let out = parse_slash_with(
            "/mount chocobo",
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
                mounted: true,
                ..Default::default()
            },
        );
        assert!(
            matches!(
                out,
                SlashOutcome::Feedback(CommandFeedback::GameMessage {
                    resource: MessageResource::Errors,
                    index: error_message::WHILE_MOUNTED,
                    ..
                })
            ),
            "{out:?}"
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

    /// `/sea` and `/search` ask for the current area, `all` for every area.
    /// Filters have no observed request, so they name the gap. Omitting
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
            };
            assert!(
                matches!(&out, SlashOutcome::PlayerSearch(submit) if *submit == want),
                "{line}: {out:?}"
            );
        }
        for line in [
            "/sea all whm",
            "/sea 40-60 whm",
            "/sea whm 40-60 sch",
            "/sea whm 0",
            "/sea whm 100",
            "/sea whm 40-",
            "/sea warrior",
        ] {
            assert!(
                matches!(
                    parse_with_registry(line, with),
                    SlashOutcome::Feedback(CommandFeedback::ExtensionText(ref text))
                        if text == "/search: not supported yet"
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
            ("/sea rune", None, None),
        ] {
            let out = parse_with_registry(line, registry);
            if line == "/sea rune" {
                assert!(!matches!(out, SlashOutcome::PlayerSearch(_)), "{line}");
                continue;
            }
            let want = PlayerSearchSubmit {
                scope: PlayerSearchScope::CurrentArea,
                origin: SearchOrigin::Command,
                filter: SearchFilter { job, levels },
                zone: None,
                name: None,
            };
            assert!(
                matches!(&out, SlashOutcome::PlayerSearch(submit) if *submit == want),
                "{line}: {out:?}"
            );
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

    #[test]
    fn targetenemy_skips_npcs() {
        let entities = vec![
            ent(1, "Vendor", EntityKind::Npc, 2.0, 0.0),
            ent(2, "Goblin", EntityKind::Mob, 8.0, 0.0),
        ];
        assert!(matches!(
            parse_slash_t("/targetbnpc", &entities, origin(), None, None),
            SlashOutcome::SetTarget(Some(2))
        ));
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

    #[test]
    fn follow_without_anyone_to_follow_is_a_command_error() {
        for line in ["/follow", "/follow Zzzqq"] {
            let out = parse_slash_t(line, &empty_entities(), origin(), None, None);
            assert!(is_command_error(&out, line), "{line}: {out:?}");
        }
    }

    #[test]
    fn target_clears_with_no_arg() {
        let out = parse_slash_t("/target", &empty_entities(), origin(), Some(7), None);
        assert!(matches!(out, SlashOutcome::SetTarget(None)));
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

    /// Typed while engaged, `/logout` prints and sends nothing in the
    /// reference. Its `/shutdown` refusal was not observed, so that arms.
    #[test]
    fn logout_is_silent_while_engaged_but_shutdown_still_arms() {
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
                    attack_stance: true,
                    ..Default::default()
                },
            )
        };
        for line in ["/logout", "/logout on"] {
            assert!(is_silent(&parse(line)), "{line}");
        }
        assert!(matches!(parse("/shutdown"), SlashOutcome::Commands(_)));
        assert!(matches!(
            parse("/logout off"),
            SlashOutcome::Command(AgentCommand::ReqLogout {
                kind: ReqLogoutKind::LogoutOff
            })
        ));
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
        assert!(matches!(
            parse("/logout off"),
            SlashOutcome::Command(AgentCommand::ReqLogout {
                kind: ReqLogoutKind::LogoutOff
            })
        ));
    }

    #[test]
    fn logout_rejects_unknown_arg() {
        for s in ["/logout please", "/logout 1", "/shutdown maybe"] {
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
        match parse_slash_t("/random", &empty_entities(), origin(), None, None) {
            SlashOutcome::Command(AgentCommand::RollDice) => {}
            other => panic!("expected Command(RollDice), got {other:?}"),
        }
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

        // 0x1CE is the Lower Jeuno food-shop interior in
        // research/xi-tools/docs/zone/subareas.md "Worked example -- Lower Jeuno (`ROM/1/41`, zone 245)".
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
    fn attack_on_preserves_current_target_engage_prechecks() {
        let entities = vec![
            ent(42, "Bao Bat", EntityKind::Mob, 40.0, 0.0),
            ent(7, "on", EntityKind::Mob, 1.0, 0.0),
        ];
        assert_eq!(
            too_far_target(parse_slash_t(
                "/attack on",
                &entities,
                origin(),
                Some(42),
                None
            )),
            "Bao Bat"
        );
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
    fn attack_out_of_engage_range_stays_local() {
        let entities = vec![ent(42, "Bao Bat", EntityKind::Mob, 40.0, 0.0)];
        assert_eq!(
            too_far_target(parse_slash_t(
                "/attack",
                &entities,
                origin(),
                Some(42),
                None
            )),
            "Bao Bat"
        );
    }

    /// The target named by the battle table's too-far entry.
    fn too_far_target(out: SlashOutcome) -> String {
        match out {
            SlashOutcome::Feedback(CommandFeedback::GameMessage {
                resource: MessageResource::Basic,
                index: command_surface::basic_message::TOO_FAR_AWAY,
                target_name: Some(name),
                ..
            }) => name,
            other => panic!("expected the range rejection, got {other:?}"),
        }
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
    fn checkparam_reads_the_players_own_parameters_for_me_and_for_no_target() {
        let entities = vec![ent(7, "Me", EntityKind::Pc, 0.0, 0.0)];
        for line in ["/checkparam <me>", "/checkparam"] {
            match parse_slash_as(line, &entities, None, Some(7), &[], None, None) {
                SlashOutcome::Command(AgentCommand::CheckTarget {
                    target_id, kind, ..
                }) => {
                    assert_eq!(target_id, 7, "{line}");
                    assert_eq!(kind, CheckKind::CheckParam, "{line}");
                }
                other => panic!("{line}: expected CheckTarget, got {other:?}"),
            }
        }
        let out = parse_slash_as("/check", &entities, None, Some(7), &[], None, None);
        assert!(is_command_error(&out, "/check"), "{out:?}");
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

    /// The form retail macros are written in, and the one a player types.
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

    /// `<st>` and its suffixed forms open retail's sub-target cursor instead of
    /// resolving a target here.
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
            parse_slash_as("/ma Cure", &entities, Some(7), None, &[], None, None),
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
        for line in ["/ws \"Fast Blade\" <ft>", "/ws \"Fast Blade\" <nope>"] {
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
                        item_names: &|_| vec!["Pickaxe".to_owned()],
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
    #[test]
    fn help_command_returns_multiline_listing() {
        for slash in ["/help", "/?", "/h"] {
            let out = parse_slash_t(slash, &empty_entities(), origin(), None, None);
            match out {
                SlashOutcome::Feedback(CommandFeedback::ExtensionText(s)) => {
                    assert!(s.starts_with("=== Retail commands"), "{slash}: {s}");
                    assert!(s.contains("/follow"), "{slash} missing /follow");
                    assert!(s.contains("/help"), "{slash} missing /help self-reference");
                }
                other => panic!("expected SystemMessage from {slash}, got {other:?}"),
            }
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

    /// A retail command with no handler says so when it is given something
    /// to do. A word that is no command prints nothing, as in the reference.
    #[test]
    fn a_retail_command_kuluu_lacks_says_so_and_an_unknown_word_does_not() {
        match parse_slash_t("/recast Cure", &empty_entities(), origin(), None, None) {
            SlashOutcome::Feedback(CommandFeedback::ExtensionText(s)) => {
                assert_eq!(s, "/recast: not supported yet");
            }
            other => panic!("expected a not-supported message, got {other:?}"),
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
            "/bell",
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
    const NATIVE_TEXT_EXEMPTIONS: &[(&str, &str)] = &[
        (
            "help",
            "kuluu-next-1yjl.2: /help lists commands instead of calling for help",
        ),
        ("?", "kuluu-next-1yjl.2"),
        (
            "clock",
            "kuluu-next-1yjl.2: /clock toggles a widget instead of printing the time",
        ),
        ("logout", "kuluu-next-vtci: logout prompt and status lines"),
        ("shutdown", "kuluu-next-vtci"),
    ];

    /// The baseline profile answers the retail set only, so a retail handler
    /// that composes its own English prints a line the reference never does.
    /// The one line allowed names a form Kuluu has not built.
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
                            assert!(
                                text.ends_with(UNSUPPORTED_SUFFIX),
                                "`{line}` printed native text: {text}"
                            );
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
    fn bell_notes_span_the_two_octave_wire_range() {
        use ffxi_proto::map::emote;
        assert_eq!(parse_bell_note("c4"), Some(emote::BELL_NOTE_MIN));
        assert_eq!(parse_bell_note("c#4"), Some(emote::BELL_NOTE_MIN + 1));
        assert_eq!(parse_bell_note("db4"), Some(emote::BELL_NOTE_MIN + 1));
        assert_eq!(parse_bell_note("c5"), Some(emote::BELL_NOTE_MIN + 12));
        assert_eq!(parse_bell_note("c6"), Some(emote::BELL_NOTE_MAX));
        assert_eq!(parse_bell_note("6"), Some(emote::BELL_NOTE_MIN));
        assert_eq!(parse_bell_note("30"), Some(emote::BELL_NOTE_MAX));
        assert_eq!(parse_bell_note("c#6"), None, "past the top octave");
        assert_eq!(parse_bell_note("31"), None);
        assert_eq!(parse_bell_note("h4"), None);

        let (id, _, param, ..) = expect_emote(parse_slash_t(
            "/bell e4",
            &[],
            WireVec3::default(),
            None,
            None,
        ));
        assert_eq!(id, emote::BELL);
        assert_eq!(param, emote::BELL_NOTE_MIN + 4);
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
