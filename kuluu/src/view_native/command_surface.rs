use std::collections::HashMap;

use bevy::prelude::Resource;

use ffxi_dat::main_dll::{CommandClass, CommandTable};
use kuluu_render::hud::action_names::ActionNames;

/// Retail reserves every line beginning with this, so nothing a player could
/// legally say is lost to it.
/// The retail reservation is unverified.
pub const RETAIL_PREFIX: char = '/';
/// Kuluu's own commands. Every name in the client's table carries exactly one
/// leading slash, so a doubled one can't collide with a command Square
/// Enix adds later. Windower reached the same place for the same reason;
/// Ashita put addons on a single slash and its addons have had to dodge retail
/// names ever since (its `clock` addon answers to `/time` because `/clock` was
/// taken).
/// The retail name clash is an unverified community lead.
pub const EXTENSION_PREFIX: &str = "\u{002F}\u{002F}";
/// Separates an owner from a command in the fully qualified extension form,
/// `//kuluu:lights`. Bare `//lights` resolves while nothing else claims it.
pub const OWNER_SEPARATOR: char = ':';
/// The owner first-party commands register under.
pub const FIRST_PARTY_OWNER: &str = "kuluu";
/// The extension surface's own help. Exempt from [`EnabledSets`] because it is
/// how a player finds out which sets exist and which are off.
pub const EXTENSION_HELP_NAMES: &[&str] = &["?", "help"];

/// Which surface a command belongs to, and therefore how it is typed and
/// whether it can be switched off.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CommandSet {
    /// A command the retail client itself accepts. Typed under
    /// [`RETAIL_PREFIX`] and not switchable.
    Retail,
    /// Gameplay Kuluu offers that retail has no command for.
    Core,
    /// Debugging and tooling.
    Dev,
    /// Driving and inspecting an agent session.
    Agent,
}

impl CommandSet {
    pub const ALL: [CommandSet; 4] = [
        CommandSet::Retail,
        CommandSet::Core,
        CommandSet::Dev,
        CommandSet::Agent,
    ];

    /// The word `//set` names this set by.
    pub const fn word(self) -> &'static str {
        match self {
            CommandSet::Retail => "retail",
            CommandSet::Core => "core",
            CommandSet::Dev => "dev",
            CommandSet::Agent => "agent",
        }
    }

    pub const fn is_retail(self) -> bool {
        matches!(self, CommandSet::Retail)
    }
}

/// Which sets answer. Retail is not switchable; the rest are all on until the
/// runtime toggle and the per-server policy land.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EnabledSets {
    core: bool,
    dev: bool,
    agent: bool,
}

impl Default for EnabledSets {
    fn default() -> Self {
        Self {
            core: true,
            dev: true,
            agent: true,
        }
    }
}

impl EnabledSets {
    pub fn is_enabled(&self, set: CommandSet) -> bool {
        match set {
            CommandSet::Retail => true,
            CommandSet::Core => self.core,
            CommandSet::Dev => self.dev,
            CommandSet::Agent => self.agent,
        }
    }

    pub fn set_enabled(&mut self, set: CommandSet, on: bool) {
        match set {
            CommandSet::Retail => {}
            CommandSet::Core => self.core = on,
            CommandSet::Dev => self.dev = on,
            CommandSet::Agent => self.agent = on,
        }
    }
}

/// Which slash commands exist, per the client the player installed, plus which
/// of Kuluu's own sets answer.
#[derive(Resource, Debug, Clone, Default)]
pub struct CommandSurface {
    table: CommandTable,
    pub enabled: EnabledSets,
    /// The install's mount names by mount number, the vocabulary of `/mount`.
    mount_names: ffxi_dat::MenuTextTable,
    /// The install's pet commands, the vocabulary of `/pet` and `/bstpet`.
    /// `None` when the install's command tables could not be read.
    pet_commands: Option<PetCommandVocabulary>,
    /// The install's spell names and kinds, the vocabulary of `/magic`,
    /// `/ninjutsu` and `/song`. `None` when the spell tables could not be read.
    spells: Option<SpellVocabulary>,
    /// The install's weapon skill names, the vocabulary of `/weaponskill`.
    /// `None` when the command names could not be read.
    weapon_skills: Option<WeaponSkillVocabulary>,
    /// The install's patch stamp, which `/ver` prints. `None` when the install
    /// carries no stamp.
    client_version: Option<String>,
}

/// One spell as the install names and classes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpellEntry {
    pub id: u16,
    pub kind: ffxi_dat::spell_info::MagicType,
    pub name: String,
}

/// The install's spell names, which keep the punctuation the player types
/// ("Utsusemi: Ichi").
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SpellVocabulary {
    entries: Vec<SpellEntry>,
}

impl SpellVocabulary {
    pub fn new(entries: Vec<SpellEntry>) -> Self {
        Self { entries }
    }

    fn from_dat_root(root: &ffxi_dat::DatRoot) -> Option<Self> {
        use ffxi_dat::spell_catalog::{OriginalSpellCatalog, SpellId};
        let catalog = OriginalSpellCatalog::open(root)
            .map_err(|e| tracing::warn!(error = %e, "no install spell names; spell words use the built-in names"))
            .ok()?;
        let entries = (1..ffxi_dat::spell_catalog::SPELL_TEXT_SLOT_COUNT as u16)
            .filter_map(|id| {
                let entry = catalog.entry(SpellId(id)).ok()?;
                (!entry.name.is_empty()).then(|| SpellEntry {
                    id,
                    kind: entry.category,
                    name: entry.name.to_owned(),
                })
            })
            .collect();
        Some(Self { entries })
    }

    /// The spell with this name, without regard to letter case.
    pub fn by_name(&self, name: &str) -> Option<&SpellEntry> {
        self.entries
            .iter()
            .find(|e| e.name.eq_ignore_ascii_case(name))
    }

    pub fn by_id(&self, id: u16) -> Option<&SpellEntry> {
        self.entries.iter().find(|e| e.id == id)
    }
}

/// The install's weapon skill names, which keep the punctuation the player
/// types ("Blade: Ten").
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WeaponSkillVocabulary {
    entries: Vec<(u16, String)>,
}

impl WeaponSkillVocabulary {
    pub fn new(entries: Vec<(u16, String)>) -> Self {
        Self { entries }
    }

    fn from_dat_root(root: &ffxi_dat::DatRoot) -> Option<Self> {
        let text = ffxi_dat::command_text::OriginalCommandTextTable::open(root)
            .map_err(|e| tracing::warn!(error = %e, "no install weapon skill names; typed words use the built-in names"))
            .ok()?;
        let entries = text
            .weapon_skill_names()
            .map(|(id, name)| (id, name.to_owned()))
            .collect();
        Some(Self { entries })
    }

    /// The id of the whole name, without regard to ASCII letter case, known to
    /// the player or not. A static read of game 30261102_0 shows the reference
    /// compares the whole name so (`f_10224850`, `f_101ca150`).
    pub fn id_for(&self, name: &str) -> Option<u16> {
        self.entries
            .iter()
            .find(|(_, n)| n.eq_ignore_ascii_case(name))
            .map(|&(id, _)| id)
    }
}

/// A command kind from the install's command metadata
/// ([`ffxi_dat::catalogue_icons::OriginalCommandIconTable::kind`]).
const KIND_PET_COMMAND: u8 = 2;
const KIND_READY_MOVE: u8 = 18;
/// The kinds whose name lookup asks for the abilities only while the player holds
/// none: pet commands, blood pacts and ready moves.
const PET_LOOKUP_KINDS: [u8; 4] = [KIND_PET_COMMAND, 6, 10, KIND_READY_MOVE];
/// Job abilities and pet abilities occupy these ranges of the shared
/// command ordinals; the action request carries the ordinal less
/// [`ABILITY_ORDINAL_BASE`]. Bit `n` of the server's pet ability list is
/// ordinal `PET_ORDINAL_BASE + n`.
const ABILITY_ORDINAL_BASE: u16 = 512;
const PET_ORDINAL_BASE: u16 = 1024;
const ABILITY_RANGE_END: u16 = 1536;

/// One pet ability or pet command as the install names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PetCommandEntry {
    /// The shared command ordinal, from 512 to 1535.
    pub ordinal: u16,
    pub kind: u8,
    pub name: String,
}

/// The install's job ability and pet ability names with their kinds.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PetCommandVocabulary {
    entries: Vec<PetCommandEntry>,
    /// The kind of command each group entry stands for, by ordinal.
    member_kinds: HashMap<u16, u8>,
}

/// The command kinds that refill one charge at a time: Quick Draw shots,
/// stratagems and Ready moves.
const CHARGE_KINDS: [u8; 3] = [9, 15, KIND_READY_MOVE];

impl PetCommandVocabulary {
    pub fn new(mut entries: Vec<PetCommandEntry>) -> Self {
        entries.sort_by_key(|e| e.ordinal);
        Self {
            entries,
            member_kinds: HashMap::new(),
        }
    }

    pub fn with_member_kinds(mut self, member_kinds: HashMap<u16, u8>) -> Self {
        self.member_kinds = member_kinds;
        self
    }

    /// The id of a job ability or pet ability with this install name, in any
    /// letter case, held or not. A pet ability wins over a job ability.
    pub fn ability_id(&self, name: &str) -> Option<u16> {
        self.entries
            .iter()
            .rev()
            .find(|e| e.name != "." && e.name.eq_ignore_ascii_case(name))
            .map(|e| e.ordinal - ABILITY_ORDINAL_BASE)
    }

    /// Whether a lookup of this name with a pet out makes the client ask the server
    /// for the player's abilities. A name that is no ability does not.
    pub fn name_lookup_asks(&self, name: &str, none_held: bool) -> bool {
        self.ability_id(name)
            .and_then(|id| self.kind(id))
            .is_some_and(|kind| none_held || !PET_LOOKUP_KINDS.contains(&kind))
    }

    /// The ability whose recast a named ability reads. A group of charge
    /// abilities reads its first held member, and any other ability itself.
    pub fn timer_ability(&self, ability_id: u16, held: impl IntoIterator<Item = u16>) -> u16 {
        let member_kind = ability_id
            .checked_add(ABILITY_ORDINAL_BASE)
            .and_then(|ordinal| self.member_kinds.get(&ordinal))
            .filter(|kind| CHARGE_KINDS.contains(kind));
        member_kind
            .and_then(|&kind| held.into_iter().find(|&id| self.kind(id) == Some(kind)))
            .unwrap_or(ability_id)
    }

    /// Whether this ability is one of those that refill a charge at a time.
    pub fn has_charges(&self, ability_id: u16) -> bool {
        self.kind(ability_id)
            .is_some_and(|kind| CHARGE_KINDS.contains(&kind))
    }

    fn kind(&self, ability_id: u16) -> Option<u8> {
        let ordinal = ability_id.checked_add(ABILITY_ORDINAL_BASE)?;
        self.entry(ordinal).map(|e| e.kind)
    }

    fn from_dat_root(root: &ffxi_dat::DatRoot) -> Option<Self> {
        use ffxi_dat::catalogue_icons::OriginalCommandIconTable;
        use ffxi_dat::command_text::{CommandOrdinal, OriginalCommandTextTable};
        let text = OriginalCommandTextTable::open(root)
            .map_err(|e| tracing::warn!(error = %e, "no command names; /pet answers nothing"))
            .ok()?;
        let meta = OriginalCommandIconTable::open(root)
            .map_err(|e| tracing::warn!(error = %e, "no command kinds; /pet answers nothing"))
            .ok()?;
        let entries = (ABILITY_ORDINAL_BASE..ABILITY_RANGE_END)
            .filter_map(|ordinal| {
                let kind = meta.kind(CommandOrdinal(ordinal))?;
                let name = text.entry(CommandOrdinal(ordinal))?.name;
                (!name.is_empty()).then(|| PetCommandEntry {
                    ordinal,
                    kind,
                    name: name.to_owned(),
                })
            })
            .collect();
        let member_kinds = (ABILITY_ORDINAL_BASE..ABILITY_RANGE_END)
            .filter_map(|ordinal| Some((ordinal, meta.member_kind(CommandOrdinal(ordinal))?)))
            .collect();
        Some(Self {
            entries,
            member_kinds,
        })
    }

    fn entry(&self, ordinal: u16) -> Option<&PetCommandEntry> {
        self.entries
            .binary_search_by_key(&ordinal, |e| e.ordinal)
            .ok()
            .map(|i| &self.entries[i])
    }

    /// The ability id `/pet <name>` sends. The name, in any letter case, may
    /// be one of the pet's abilities (`pet_known`, the server's pet bits) or
    /// a pet command among the player's job abilities (`job_known`, ability
    /// ids). The reference refused a job ability that is not a pet command
    /// (Call Beast) and a pet command the job does not hold (Heel as SMN).
    pub fn pet_ability(&self, name: &str, job_known: &[u16], pet_known: &[u16]) -> Option<u16> {
        let named = |ordinal: u16| {
            self.entry(ordinal)
                .filter(|e| e.name.eq_ignore_ascii_case(name))
        };
        pet_known
            .iter()
            .filter_map(|&bit| bit.checked_add(PET_ORDINAL_BASE))
            .filter(|&ordinal| ordinal < ABILITY_RANGE_END)
            .find(|&ordinal| named(ordinal).is_some())
            .or_else(|| {
                job_known
                    .iter()
                    .filter_map(|&id| id.checked_add(ABILITY_ORDINAL_BASE))
                    .filter(|&ordinal| ordinal < PET_ORDINAL_BASE)
                    .find(|&ordinal| named(ordinal).is_some_and(|e| e.kind == KIND_PET_COMMAND))
            })
            .map(|ordinal| ordinal - ABILITY_ORDINAL_BASE)
    }

    /// The job ability id with this install name, in any letter case, held or
    /// not: the server decides whether the player may use it.
    pub fn job_ability_id(&self, name: &str) -> Option<u16> {
        self.entries
            .iter()
            .filter(|e| (ABILITY_ORDINAL_BASE..PET_ORDINAL_BASE).contains(&e.ordinal))
            .find(|e| e.name.eq_ignore_ascii_case(name))
            .map(|e| e.ordinal - ABILITY_ORDINAL_BASE)
    }

    /// The job ability the player holds under this name, in any letter case.
    pub fn job_ability(&self, name: &str, job_known: &[u16]) -> Option<(u16, &str)> {
        job_known
            .iter()
            .filter_map(|&id| id.checked_add(ABILITY_ORDINAL_BASE).map(|o| (id, o)))
            .filter(|&(_, ordinal)| ordinal < PET_ORDINAL_BASE)
            .find_map(|(id, ordinal)| {
                let entry = self.entry(ordinal)?;
                entry
                    .name
                    .eq_ignore_ascii_case(name)
                    .then_some((id, entry.name.as_str()))
            })
    }

    /// The ability id `/bstpet <number>` sends: the pet's ready moves in the
    /// order of the server's pet bits, counted from one. A pet whose
    /// abilities are all blood pacts has none.
    pub fn ready_move(&self, number: usize, pet_known: &[u16]) -> Option<u16> {
        let mut bits: Vec<u16> = pet_known.to_vec();
        bits.sort_unstable();
        bits.into_iter()
            .filter_map(|bit| bit.checked_add(PET_ORDINAL_BASE))
            .filter(|&ordinal| {
                self.entry(ordinal)
                    .is_some_and(|e| e.kind == KIND_READY_MOVE)
            })
            .nth(number.checked_sub(1)?)
            .map(|ordinal| ordinal - ABILITY_ORDINAL_BASE)
    }
}

impl CommandSurface {
    pub fn new(table: CommandTable) -> Self {
        Self {
            table,
            enabled: EnabledSets::default(),
            mount_names: ffxi_dat::MenuTextTable::default(),
            pet_commands: None,
            spells: None,
            weapon_skills: None,
            client_version: None,
        }
    }

    pub fn with_client_version(mut self, version: Option<String>) -> Self {
        self.client_version = version;
        self
    }

    /// The selected install's patch stamp, such as `30261102_0`.
    pub fn client_version(&self) -> Option<&str> {
        self.client_version.as_deref()
    }

    pub fn with_spells(mut self, vocabulary: SpellVocabulary) -> Self {
        self.spells = Some(vocabulary);
        self
    }

    /// The install's spells, or `None` when they could not be read.
    pub fn spells(&self) -> Option<&SpellVocabulary> {
        self.spells.as_ref()
    }

    pub fn with_pet_commands(mut self, vocabulary: PetCommandVocabulary) -> Self {
        self.pet_commands = Some(vocabulary);
        self
    }

    /// The install's pet commands, or `None` when they could not be read.
    pub fn pet_commands(&self) -> Option<&PetCommandVocabulary> {
        self.pet_commands.as_ref()
    }

    pub fn with_weapon_skills(mut self, vocabulary: WeaponSkillVocabulary) -> Self {
        self.weapon_skills = Some(vocabulary);
        self
    }

    /// The install's weapon skills, or `None` when they could not be read.
    pub fn weapon_skills(&self) -> Option<&WeaponSkillVocabulary> {
        self.weapon_skills.as_ref()
    }

    /// The install's action names by id, for the menus that list actions.
    pub fn action_names(&self) -> ActionNames {
        let spells = self.spells.iter().flat_map(|v| &v.entries);
        let abilities = self.pet_commands.iter().flat_map(|v| &v.entries);
        let weapon_skills = self.weapon_skills.iter().flat_map(|v| &v.entries);
        ActionNames::new(
            spells.map(|e| (e.id, e.name.clone())).collect(),
            abilities
                .filter(|e| e.name != ".")
                .map(|e| (e.ordinal - ABILITY_ORDINAL_BASE, e.name.clone()))
                .collect(),
            weapon_skills.cloned().collect(),
        )
    }

    pub fn with_mount_names(mut self, names: ffxi_dat::MenuTextTable) -> Self {
        self.mount_names = names;
        self
    }

    /// The number of the mount with this name, without regard to letter case.
    pub fn mount_number(&self, name: &str) -> Option<u32> {
        (0..self.mount_names.len() as u32).find(|&i| {
            self.mount_names
                .get(i as u16)
                .is_some_and(|n| !n.is_empty() && n.eq_ignore_ascii_case(name))
        })
    }

    /// Read from the install beside `dat_root`. An install whose table could
    /// not be located yields a surface that still answers long forms.
    pub fn from_dat_root(dat_root: Option<&ffxi_dat::DatRoot>) -> Self {
        let table = dat_root
            .and_then(|root| kuluu_render::scheduler_runtime::main_dll_for_root(root.root()))
            .map(|dll| dll.commands())
            .unwrap_or_default();
        if table.is_empty() {
            tracing::warn!(
                "no slash-command table in the install; retail commands answer to their long \
                 form only"
            );
        }
        let surface = Self::new(table).with_mount_names(
            dat_root
                .map(|root| {
                    ffxi_dat::MenuTextTable::open_from_root(
                        root,
                        ffxi_dat::menu_text::MOUNT_NAME_FILE_ID,
                    )
                })
                .unwrap_or_default(),
        );
        let surface = surface.with_client_version(
            dat_root.and_then(|root| ffxi_dat::ClientProfile::probe_in(root).patch_version),
        );
        let surface = match dat_root.and_then(PetCommandVocabulary::from_dat_root) {
            Some(vocabulary) => surface.with_pet_commands(vocabulary),
            None => surface,
        };
        let surface = match dat_root.and_then(SpellVocabulary::from_dat_root) {
            Some(vocabulary) => surface.with_spells(vocabulary),
            None => surface,
        };
        match dat_root.and_then(WeaponSkillVocabulary::from_dat_root) {
            Some(vocabulary) => surface.with_weapon_skills(vocabulary),
            None => surface,
        }
    }

    /// False when the table could not be read, which is the only state in
    /// which a retail alias goes unrecognised.
    pub fn table_loaded(&self) -> bool {
        !self.table.is_empty()
    }

    /// The command id `word` names, or `None` when this client has no such
    /// command.
    pub fn id_for(&self, word: &str) -> Option<u16> {
        self.table.id_for(word)
    }

    /// The states in which the client runs the command `word` names. `None` for a
    /// word outside the table, and for a table whose rows carry no class.
    pub fn class_for(&self, word: &str) -> Option<CommandClass> {
        self.table.class_for(word)
    }

    /// The long form of the command `word` names. Falls back to `word` itself,
    /// which is what lets an unreadable table still resolve `/attack`.
    pub fn canonical<'a>(&'a self, word: &'a str) -> &'a str {
        self.table
            .id_for(word)
            .and_then(|id| self.table.canonical(id))
            .unwrap_or(word)
    }

    /// Every name of the install's table in row order, as `/?` lists them.
    pub fn command_names(&self) -> impl Iterator<Item = &str> {
        self.table.entries().iter().map(|c| c.name.as_str())
    }

    /// Every name this client accepts for one command, long form first.
    pub fn names_for(&self, id: u16) -> impl Iterator<Item = &str> {
        self.table.names_for(id)
    }

    /// Every name for the command `word` belongs to, long form first; just
    /// `word` when the table does not name it.
    pub fn alias_group(&self, word: &str) -> Vec<&str> {
        match self.table.id_for(word) {
            Some(id) => self.names_for(id).collect(),
            None => Vec::new(),
        }
    }
}

/// An install message table a [`CommandFeedback::GameMessage`] indexes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MessageResource {
    /// The system-message table: each entry carries its own chat mode.
    System,
    /// The battle message table: each entry carries its own chat mode.
    Basic,
    /// The table of command and action refusals. Its entries carry no chat
    /// mode; the reference printed every observed one in
    /// [`ERROR_MESSAGE_CHAT_MODE`].
    Errors,
    /// The table of client notices, which holds the option command lines. Its
    /// entries carry no chat mode; the reference printed every observed one
    /// in [`NOTICE_MESSAGE_CHAT_MODE`].
    Notices,
    /// The table of client format strings, such as `You do not possess a map
    /// of %s.`. Its entries carry no chat mode; the reference printed the one
    /// observed here in [`NOTICE_MESSAGE_CHAT_MODE`]
    /// (docs/command-feedback-observations.json).
    Formats,
    /// The table of client refusal strings, such as `There is no map for this
    /// area.`. Its entries carry no chat mode; the reference printed the one
    /// observed here in pink, which is [`ERROR_MESSAGE_CHAT_MODE`].
    Refusals,
    /// The table of result lines, such as `Executing auto-disconnect.`. Its
    /// entries carry no chat mode; the reference printed the one observed
    /// here in [`NOTICE_MESSAGE_CHAT_MODE`]
    /// (docs/config-client-local-paired-observations-20261128.json).
    Results,
}

/// Entries of [`MessageResource::System`].
pub mod system_message {
    /// "There are no party members." The reference adds it to a party chat
    /// line sent outside a party (docs/command-sweep-20261111-b.json).
    pub const NO_PARTY_MEMBERS: u16 = 36;
    /// "You cannot use that command in the specified chat mode."
    pub const NOT_IN_CHAT_MODE: u16 = 105;
    /// "Your Friend List online status has been changed to "Online.""
    pub const FRIEND_LIST_ONLINE: u16 = 118;
    /// The same line for "Away."
    pub const FRIEND_LIST_AWAY: u16 = 119;
    /// The same line for "Invisible."
    pub const FRIEND_LIST_INVISIBLE: u16 = 121;
    /// "Auto-target: ON."
    pub const AUTO_TARGET_ON: u16 = 127;
    /// "Auto-target: OFF."
    pub const AUTO_TARGET_OFF: u16 = 128;
    /// "I'll look after your items, kupo!", which the client prints with the
    /// Moogle as speaker (docs/moogle-storage-observations.md).
    pub const MOOGLE_LOOK_AFTER_ITEMS: u16 = 46;
}

/// Entries of [`MessageResource::Basic`] that word a refused engage.
pub mod basic_message {
    /// "Cannot attack. Your target is already claimed."
    pub const ALREADY_CLAIMED: u16 = 12;
    /// "<target> is too far away."
    pub const TOO_FAR_AWAY: u16 = 78;
    /// "You cannot attack that target." An NPC is targetable but not
    /// attackable (vendor/server/src/map/enums/msg_basic.h,
    /// CannotAttackTarget = 446).
    pub const CANNOT_ATTACK_TARGET: u16 = 446;
}

/// Entries of [`MessageResource::Errors`] on the 2026-09 and 2026-10 retail
/// builds. The reference printed each for the state its name gives
/// (docs/command-feedback-observations.json, docs/command-sweep-20261111.json).
pub mod error_message {
    /// "You cannot use that command while viewing the chat log." The cursor is
    /// on a log window or its full view (docs/charts/chat-client-side-lines.md).
    pub const WHILE_VIEWING_CHAT_LOG: u16 = 66;
    /// "You cannot use that command while trading."
    pub const WHILE_TRADING: u16 = 83;
    /// "You cannot use that command while making delivery arrangements."
    pub const WHILE_SENDING_DELIVERY: u16 = 84;
    /// "You cannot use that command while checking your delivery box."
    pub const WHILE_CHECKING_DELIVERY: u16 = 85;
    /// Enter on an auction row while an own bid waits for its result
    /// (docs/charts/chat-client-side-lines.md#auction-house-result-lines).
    pub const BID_UNANSWERED: u16 = 110;
    /// "You must wait longer before repeating that action." A synthesis request still waits for its
    /// answer.
    pub const REPEATED_TOO_SOON: u16 = 100;
    /// "No trade targets in range."
    pub const NO_TRADE_TARGETS: u16 = 127;
    /// The wait before the next mount.
    pub const WAIT_BEFORE_MOUNTING: u16 = 76;
    /// The MP cost of the row is not held.
    pub const NOT_ENOUGH_MP: u16 = 88;
    /// A Blue Magic spell that is not set.
    pub const BLUE_SPELL_NOT_SET: u16 = 181;
    /// A change to the automaton's set while the automaton is out.
    pub const AUTOMATON_IS_OUT: u16 = 184;
    /// A dance group that the other stance shuts off.
    pub const STANCE_SHUTS_OFF_DANCE: u16 = 189;
    /// "Cannot attack target." The answer to `/attack` with a target argument;
    /// the bare word takes [`super::basic_message::CANNOT_ATTACK_TARGET`].
    pub const CANNOT_ATTACK: u16 = 149;
    /// "Incorrect job, job level too low, or required ability not activated."
    pub const WRONG_JOB_OR_LEVEL: u16 = 87;
    /// "You must wait longer to use that spell."
    pub const SPELL_ON_RECAST: u16 = 89;
    /// "You must specify a valid target for that spell."
    pub const NO_SPELL_TARGET: u16 = 90;
    /// "You must specify a valid target for that ability."
    pub const NO_ABILITY_TARGET: u16 = 93;
    /// "Not enough TP."
    pub const NOT_ENOUGH_TP: u16 = 95;
    /// "You do not possess that chair."
    pub const CHAIR_NOT_POSSESSED: u16 = 194;
    /// "You must wait longer to use that ability."
    pub const ABILITY_ON_RECAST: u16 = 92;
    /// "You are unable to use Trust magic at this time."
    pub const TRUST_NOT_NOW: u16 = 191;
    /// "You cannot perform that action on the selected sub-target."
    pub const ON_SELECTED_SUB_TARGET: u16 = 164;
    /// "You must close the currently open window to use that command."
    pub const CLOSE_OPEN_WINDOW: u16 = 69;
    /// "You cannot use that command while mounted." The reference printed it
    /// for `/mount` typed while riding (docs/action-shorthand-observations.json).
    pub const WHILE_MOUNTED: u16 = 75;
    /// The refusals of `/jump` while fishing, in synthesis, in a costume and
    /// charmed, read from the client (docs/charts/slash-commands-jump-refused.md).
    pub const WHILE_FISHING: u16 = 77;
    pub const DURING_SYNTHESIS: u16 = 78;
    pub const WHILE_CHARMED: u16 = 151;
    /// `/heal` and `/sit` also print it under a costume.
    pub const WHILE_IN_COSTUME: u16 = 177;
    /// "You cannot use that command while unconscious." The reference printed
    /// it for `/heal`, `/ma` and say text typed while defeated.
    pub const WHILE_UNCONSCIOUS: u16 = 79;
    /// "You cannot use that command while healing."
    pub const WHILE_HEALING: u16 = 81;
    /// "You cannot use that command at this time." The reference printed it
    /// for `/logout` typed while an event frame was up; entry 67 holds this
    /// text on the 2026-10 and 2026-11 installs.
    pub const NOT_AT_THIS_TIME: u16 = 67;
    /// "You cannot use that command here." The reference printed it for a
    /// spell, from the list and from `/ma`, inside the own Mog House
    /// (docs/spell-admission-action-state-restriction-observations.md).
    pub const CANNOT_USE_HERE: u16 = 68;
    /// "You cannot use that command here." `/layout` and `/remodel` print it in
    /// a house away from the home nation
    /// (docs/charts/slash-commands-mog-house-words.md).
    pub const MOG_HOUSE_AWAY_FROM_HOME: u16 = 71;
    /// "You cannot use that command while changing the layout of your room."
    /// (docs/ui-open-questions-reference-implement-084c-w443-20261225.json).
    pub const WHILE_CHANGING_LAYOUT: u16 = 80;
    /// "You cannot view maps while riding on elevators." The reference printed it in pink for
    /// the main menu's Map row.
    pub const MAP_ON_ELEVATOR: u16 = 97;
    /// "You can only use that command during battle."
    pub const ONLY_DURING_BATTLE: u16 = 82;
    /// "You need the Dual Wield ability to equip that as a sub-weapon." The
    /// reference printed it for `/equip sub` with a weapon on WAR 99
    /// (docs/solo-combat-paired-observations-20261128.json, m04).
    pub const SUB_WEAPON_NEEDS_DUAL_WIELD: u16 = 139;
    /// "You cannot request to join that player's party."
    pub const CANNOT_REQUEST_THAT_PARTY: u16 = 196;
    /// "You are unable to request to join the party of someone you have blacklisted."
    pub const CANNOT_REQUEST_FROM_BLACKLISTED: u16 = 197;
    /// "You must have a main weapon equipped before equipping a sub-weapon."
    pub const SUB_WEAPON_NEEDS_MAIN: u16 = 152;
    /// "You can only equip a sub-weapon when your main weapon is a one-handed weapon."
    pub const SUB_WEAPON_NEEDS_ONE_HANDED_MAIN: u16 = 153;
    /// "You were unable to change your equipped items."
    pub const EQUIPMENT_UNCHANGED: u16 = 142;
    /// "You cannot perform that action while sitting."
    pub const WHILE_SITTING: u16 = 160;
    /// "That cannot be used right now."
    pub const CANNOT_USE_NOW: u16 = 168;
    /// "You do not currently have access to a Mog Locker."
    pub const NO_MOG_LOCKER_ACCESS: u16 = 182;
    /// "You cannot use that command inside another character's Mog House."
    pub const ANOTHER_MOG_HOUSE: u16 = 188;
    /// "You must wait longer before repeating that action." Entry 100 holds
    /// the same text; the reference's choice between them is unobserved.
    pub const WAIT_BEFORE_REPEATING: u16 = 193;
    /// "You are not authorized to perform that action." The reference printed
    /// it for `/pcmd add` with an alter ego in the party
    /// (docs/trust-abyssea-paired-observations-zz81-20261202.json).
    pub const NOT_AUTHORIZED: u16 = 158;
    /// "Current area is not subject to conquest." Region Info > Conquest
    /// prints it in an area outside the conquest regions
    /// (docs/conquest-november-observations.md).
    pub const NOT_SUBJECT_TO_CONQUEST: u16 = 123;
    /// "You can only perform that action when participating in Conflict."
    /// The reference printed it locally for `/sprint`, `/scout` and
    /// `/quarry` outside Conflict, with no request sent
    /// (docs/slash-command-november-retrial-observations.json).
    pub const ONLY_IN_CONFLICT: u16 = 167;
    /// "Unable to execute that command. Your inventory is full." The reference
    /// printed it for a crystal Use with a full bag (kuluu-next-dd51).
    pub const INVENTORY_FULL: u16 = 140;
}

/// Entries of [`MessageResource::Notices`] that name the cause of a command
/// error (ROM/165/72.DAT on the retail-2026-10 and retail-2026-11 installs).
pub mod notice_message {
    /// "Spelling of name is incorrect." The reference printed it before the
    /// command error of '/pcmd kick' and '/pcmd leader' with no name.
    pub const NAME_SPELLING: u16 = 101;
    /// "That furnishing is not placed on this floor."
    pub const OTHER_FLOOR: u16 = 296;
    /// "(※ Note: The list of people found has been truncated.)"
    pub const SEARCH_LIST_TRUNCATED: u16 = 191;
}

/// The chat mode of both command error lines
/// (docs/command-feedback-observations.json).
pub const COMMAND_ERROR_CHAT_MODE: u8 = 157;
/// The chat mode the reference printed each observed
/// [`MessageResource::Errors`] line in.
pub const ERROR_MESSAGE_CHAT_MODE: u8 = 123;
/// The chat mode the reference printed each observed
/// [`MessageResource::Notices`] line in
/// (docs/option-command-observations.json).
pub const NOTICE_MESSAGE_CHAT_MODE: u8 = 121;
/// The chat mode of the line an equipment set's Equip prints
/// (docs/parity-scorecard/equipment.json, the Equip. Set > Equip row).
pub const EQUIP_SET_NOTICE_CHAT_MODE: u8 = 202;
/// The second line of a command error. No decoded install table holds it.
pub const COMMAND_ERROR_TEXT: &str = "...A command error occurred.";
/// Precedes the typed line in the first line of a command error.
pub const COMMAND_ERROR_ECHO_PREFIX: &str = ">> ";

/// What a command tells the player, apart from what it does. A handler in the
/// retail set returns only the first three variants, so a baseline profile
/// prints nothing the reference does not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommandFeedback {
    /// The reference prints nothing: an unknown word, or a command with no
    /// target or pending state to act on.
    Silent,
    /// The reference's two-line refusal of a command it cannot use. `echo` is
    /// the line exactly as typed, alias and spacing included.
    CommandError { echo: String },
    /// The refusal of a line that a key or a menu ran: the reference prints no echo.
    KeyCommandError,
    /// The command error after a [`MessageResource::Notices`] line that names
    /// its cause. The reference printed the cause line in the command error's
    /// chat mode.
    CommandErrorWithCause { cause: u16, echo: String },
    /// One [`MessageResource::Errors`] entry and then the command error. `echo`
    /// is `None` for a line that a key or a menu ran.
    ErrorLineAndCommandError { index: u16, echo: Option<String> },
    /// The command error with the error sound of a refused menu row. `echo` is
    /// `None` for a line that a key or a menu ran.
    SoundedCommandError { echo: Option<String> },
    /// One entry of an install message table.
    GameMessage {
        resource: MessageResource,
        index: u16,
        /// Fills the entry's target-name slot.
        target_name: Option<String>,
        /// Fills the entry's number slot.
        number: Option<u32>,
    },
    /// Entries of one install table, printed in order, such as the two-line
    /// sub-weapon refusal of `/equip`.
    GameMessages {
        resource: MessageResource,
        indices: Vec<u16>,
    },
    /// An install table entry the reference printed in a chat mode its text
    /// does not carry, such as the no-map line (mode 121).
    GameMessageInMode {
        log_mode: u8,
        resource: MessageResource,
        index: u16,
        target_name: Option<String>,
    },
    /// A [`MessageResource::System`] entry the client prints with the Moogle
    /// as its speaker.
    MoogleLine { index: u16 },
    /// The player's own `/echo` line. It takes the feedback path so that it
    /// stays behind the lines of the commands run before it.
    Echo(String),
    /// Text Kuluu composes for its own commands.
    ExtensionText(String),
    /// A fixed line the reference printed in one chat mode, with no install
    /// table entry known to supply it.
    ModeLine { log_mode: u8, text: String },
    /// Fixed lines the reference printed in one chat mode, in order.
    ModeLines { log_mode: u8, lines: Vec<String> },
    /// A command Kuluu has not built, or builds in part, whose reference
    /// output is unknown. The player sees nothing; the log names `feature`
    /// once.
    Unimplemented { feature: String },
}

impl CommandFeedback {
    pub fn game_message(resource: MessageResource, index: u16) -> Self {
        CommandFeedback::GameMessage {
            resource,
            index,
            target_name: None,
            number: None,
        }
    }

    /// An entry with a number slot, such as a set increment.
    pub fn numbered_message(resource: MessageResource, index: u16, number: u32) -> Self {
        CommandFeedback::GameMessage {
            resource,
            index,
            target_name: None,
            number: Some(number),
        }
    }
}

/// Which surface a typed line is aimed at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Surface {
    Retail,
    Extension,
}

/// A command line split into its surface, command word and argument tail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Typed<'a> {
    pub surface: Surface,
    /// Present only on the extension surface, from the `//owner:name` form.
    pub owner: Option<&'a str>,
    /// As typed on the retail surface, where the reference treats `/Say` as
    /// an unknown word (docs/command-feedback-observations.json). Lowercased
    /// on the extension surface, which Kuluu owns.
    pub word: String,
    pub rest: &'a str,
}

/// Split a submitted line. `None` when it is ordinary chat text rather than a
/// command.
pub fn classify(line: &str) -> Option<Typed<'_>> {
    let trimmed = line.trim_start();
    let body = match trimmed.strip_prefix(EXTENSION_PREFIX) {
        Some(body) => body,
        None => return classify_retail(trimmed),
    };
    let (head, rest) = split_word(body);
    let (owner, word) = match head.split_once(OWNER_SEPARATOR) {
        Some((owner, name)) => (Some(owner), name),
        None => (None, head),
    };
    (!word.is_empty()).then(|| Typed {
        surface: Surface::Extension,
        owner,
        word: word.to_ascii_lowercase(),
        rest,
    })
}

fn classify_retail(trimmed: &str) -> Option<Typed<'_>> {
    let body = trimmed.strip_prefix(RETAIL_PREFIX)?;
    let (word, rest) = split_word(body);
    (!word.is_empty()).then(|| Typed {
        surface: Surface::Retail,
        owner: None,
        word: word.to_owned(),
        rest,
    })
}

fn split_word(body: &str) -> (&str, &str) {
    match body.find(char::is_whitespace) {
        Some(at) => (&body[..at], body[at..].trim()),
        None => (body, ""),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word_of(line: &str) -> Option<(Surface, Option<String>, String, String)> {
        classify(line).map(|t| {
            (
                t.surface,
                t.owner.map(str::to_owned),
                t.word,
                t.rest.to_owned(),
            )
        })
    }

    #[test]
    fn a_single_slash_is_the_retail_surface() {
        assert_eq!(
            word_of("/attack on"),
            Some((Surface::Retail, None, "attack".into(), "on".into()))
        );
        assert_eq!(
            word_of("/Say hello world"),
            Some((Surface::Retail, None, "Say".into(), "hello world".into())),
            "the retail surface keeps the typed case"
        );
    }

    #[test]
    fn a_doubled_slash_is_the_extension_surface() {
        assert_eq!(
            word_of("\u{002F}\u{002F}lights 8"),
            Some((Surface::Extension, None, "lights".into(), "8".into()))
        );
        assert_eq!(
            word_of("\u{002F}\u{002F}kuluu:lights 8"),
            Some((
                Surface::Extension,
                Some(FIRST_PARTY_OWNER.into()),
                "lights".into(),
                "8".into()
            ))
        );
    }

    #[test]
    fn ordinary_chat_is_not_a_command() {
        for line in ["hello", "!unstuck", "@here", "", "   ", "3/4 done"] {
            assert_eq!(word_of(line), None, "{line:?}");
        }
    }

    #[test]
    fn a_bare_prefix_is_not_a_command() {
        for line in [
            "/",
            "\u{002F}\u{002F}",
            "/ say",
            "\u{002F}\u{002F} lights",
            "\u{002F}\u{002F}:",
        ] {
            assert_eq!(word_of(line), None, "{line:?}");
        }
    }

    #[test]
    fn the_argument_tail_survives_its_own_slashes() {
        let typed = classify("/tell Bob see \u{002F}\u{002F}lights").expect("a command");
        assert_eq!(typed.rest, "Bob see \u{002F}\u{002F}lights");
    }

    #[test]
    fn canonical_falls_back_to_the_typed_word_without_a_table() {
        let surface = CommandSurface::default();
        assert!(!surface.table_loaded());
        assert_eq!(surface.canonical("attack"), "attack");
        assert_eq!(surface.canonical("a"), "a", "aliases need the table");
        assert!(surface.alias_group("attack").is_empty());
    }

    #[test]
    fn retail_is_always_enabled_and_cannot_be_switched_off() {
        let mut sets = EnabledSets::default();
        sets.set_enabled(CommandSet::Retail, false);
        assert!(sets.is_enabled(CommandSet::Retail));
        sets.set_enabled(CommandSet::Dev, false);
        assert!(!sets.is_enabled(CommandSet::Dev));
        assert!(sets.is_enabled(CommandSet::Core));
    }

    #[test]
    fn every_set_has_a_distinct_word() {
        let mut words: Vec<&str> = CommandSet::ALL.iter().map(|s| s.word()).collect();
        words.sort_unstable();
        let total = words.len();
        words.dedup();
        assert_eq!(words.len(), total);
    }

    /// Weapon skill 135 keeps the colon, and 31 the apostrophe, that the
    /// built-in names drop.
    #[test]
    fn install_weapon_skills_resolve_by_their_own_names() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        let surface = CommandSurface::from_dat_root(Some(&root));
        let skills = surface.weapon_skills().expect("command text");
        assert_eq!(skills.id_for("Blade: Ten"), Some(135));
        assert_eq!(skills.id_for("rudra's storm"), Some(31));
        assert_eq!(skills.id_for("Blade Ten"), None);
        assert_eq!(skills.id_for("Blade"), None);
        let names = surface.action_names();
        assert_eq!(names.weapon_skill(135), Some("Blade: Ten"));
        assert_eq!(names.ability(114), Some("Corsair's Roll"));
        assert_eq!(names.spell(338), Some("Utsusemi: Ichi"));
    }
}
