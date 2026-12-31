//! Menu ids, routes and focus data that the input mode carries.
//!
//! Each type here is plain data. The `hud` modules that build, project and draw
//! the menus re-export the types under their old paths.

use kuluu_snapshot::SceneSnapshot;

/// Rows the Search > Area list and a region's zone list draw at once.
pub const AREA_VISIBLE_ROWS: usize = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum MenuRoute {
    WorldCommands,
    Magic,
    Abilities,
    Missions,
    Quests,
    ViewHouse,
    HelpDesk,
    Linkshell,
    RegionInfo,
    Bazaar,
    Synthesis,
    /// Status > Unity. No main menu row opens it.
    Unity,
    /// Status > Merit Points and Job Points. No main menu row opens it.
    Progression,
    /// The Alter Ego Points windows. Row 1 of Trust Ascension opens them.
    AlterEgo,
    /// Status > Trust Ascension and its Celestite windows.
    TrustAscension,
    /// The Customization row a monipulator has in place of Equipment.
    Customization,
}

impl MenuRoute {
    pub const ALL: [Self; 16] = [
        Self::WorldCommands,
        Self::Magic,
        Self::Abilities,
        Self::Missions,
        Self::Quests,
        Self::ViewHouse,
        Self::HelpDesk,
        Self::Linkshell,
        Self::RegionInfo,
        Self::Bazaar,
        Self::Synthesis,
        Self::Unity,
        Self::Progression,
        Self::AlterEgo,
        Self::TrustAscension,
        Self::Customization,
    ];

    pub const fn root_label(self) -> &'static str {
        match self {
            Self::WorldCommands => "Commands",
            Self::Magic => "Magic",
            Self::Abilities => "Abilities",
            Self::Missions => "Missions",
            Self::Quests => "Quests",
            Self::ViewHouse => "View House",
            Self::HelpDesk => "Help Desk",
            Self::Linkshell => "Linkshell",
            Self::RegionInfo => "Region Info",
            Self::Bazaar => "Bazaar",
            Self::Synthesis => "Synthesis",
            Self::Unity => "Unity",
            Self::Progression => "Progression",
            Self::AlterEgo => "Alter Ego Points",
            Self::TrustAscension => "Trust Ascension",
            Self::Customization => "Customization",
        }
    }

    /// The route whose root list a page of this route keeps drawn
    /// (`retain_route_root`). The Alter Ego Points windows open over Trust
    /// Ascension's rows.
    pub const fn list_route(self) -> Self {
        match self {
            Self::AlterEgo => Self::TrustAscension,
            route => route,
        }
    }

    pub fn from_root_label(label: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|route| *route != Self::WorldCommands && route.root_label() == label)
    }
}

/// Identifies a feature owner without storing executable provider callbacks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuProviderId(pub &'static str);

/// Page and row identifiers are local to their owning route.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct MenuPageId(pub u64);

impl MenuPageId {
    pub const ROOT: Self = Self(0);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct MenuRowId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuActionId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuProjectionGeneration(u64);

impl MenuProjectionGeneration {
    pub const fn new(generation: u64) -> Self {
        Self(generation)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuProjectionKey {
    pub route: MenuRoute,
    pub page: MenuPageId,
    pub generation: MenuProjectionGeneration,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuRowSelection {
    pub projection: MenuProjectionKey,
    pub row: MenuRowId,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AbilityCategory {
    Traits,
    Job,
    Weapon,
    Ranged,
    Mount,
    Pet,
}

impl AbilityCategory {
    pub const ALL: [Self; 6] = [
        Self::Traits,
        Self::Job,
        Self::Weapon,
        Self::Ranged,
        Self::Mount,
        Self::Pet,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Traits => "Job Traits",
            Self::Job => "Job Abil.",
            Self::Weapon => "Weapon Skl.",
            Self::Ranged => "Ranged Atk.",
            Self::Mount => "Mount",
            Self::Pet => "Pet Command",
        }
    }
    pub fn page(self) -> MenuPageId {
        MenuPageId(self as u64 + 1)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FriendView {
    ToList,
    Messages,
    OnlineStat,
}

impl FriendView {
    /// The Friend List row that opens this view.
    pub const fn row(self) -> usize {
        match self {
            Self::ToList => 0,
            Self::Messages => 1,
            Self::OnlineStat => 2,
        }
    }

    pub const fn from_row(row: usize) -> Option<Self> {
        match row {
            0 => Some(Self::ToList),
            1 => Some(Self::Messages),
            2 => Some(Self::OnlineStat),
            _ => None,
        }
    }
}

/// The own character's place in its party. It selects the Party row table and
/// the menu title.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum PartyRole {
    #[default]
    Solo,
    Member,
    Leader,
    /// The leader of a party that holds only the player, as after Rmv.
    /// Member removed the last member. The leader rows stay with Change
    /// Leader and Remove Member dim.
    LeaderAlone,
    /// The leader of the alliance's own leading party. Disband is dim.
    AllianceLeader,
    /// The leader of a party that another party's leader holds in an
    /// alliance. Disband is dim and the Alliance row reads Dissolve.
    AlliancePartyLeader,
}

impl PartyRole {
    pub fn of(snap: &SceneSnapshot) -> Self {
        Self::from_table(snap.self_char_id, &snap.party)
    }

    /// Reads the role from the published party table. A table that holds only
    /// the own character is a solo player unless its row carries the leader
    /// flag.
    pub fn from_table(self_char_id: Option<u32>, party: &[kuluu_snapshot::PartyMember]) -> Self {
        let Some(own) = self_char_id.and_then(|id| party.iter().find(|member| member.id == id))
        else {
            return Self::Solo;
        };
        let has_company = party
            .iter()
            .any(|member| member.id != own.id && member.party_no == own.party_no);
        let in_alliance = party.iter().any(|member| member.party_no != own.party_no);
        if in_alliance && own.is_party_leader && has_company {
            return if own.is_alliance_leader {
                Self::AllianceLeader
            } else {
                Self::AlliancePartyLeader
            };
        }
        match (has_company, own.is_party_leader) {
            (false, true) => Self::LeaderAlone,
            (false, false) => Self::Solo,
            (true, true) => Self::Leader,
            (true, false) => Self::Member,
        }
    }

    pub const fn is_leader(self) -> bool {
        matches!(
            self,
            Self::Leader | Self::LeaderAlone | Self::AllianceLeader | Self::AlliancePartyLeader
        )
    }

    /// The leader roles share one remembered row: their rows differ only in
    /// the dim state and labels of a few rows.
    pub const fn memory_slot(self) -> usize {
        match self {
            Self::Solo => 0,
            Self::Member => 1,
            Self::Leader | Self::LeaderAlone | Self::AllianceLeader | Self::AlliancePartyLeader => {
                2
            }
        }
    }

    /// The help bar title. The list frame shows "Party" for every role.
    pub const fn title(self) -> &'static str {
        match self {
            Self::Solo | Self::Member => "Party",
            Self::Leader | Self::LeaderAlone | Self::AllianceLeader | Self::AlliancePartyLeader => {
                "Party Leader"
            }
        }
    }
}

/// What Enter does on a Party row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartyIntent {
    /// The row does nothing yet.
    Unobserved,
    /// Leave the party at once, without a question.
    Leave,
    /// Break the party up at once, without a question.
    Disband,
    /// Print the treasure setting. The leader also gets the method list.
    Distribution,
    /// End the quartermaster setting and return to the Party rows. A party
    /// without a quartermaster sends nothing.
    DistributionLottery,
    /// Pick the member on the party list who collects the treasure.
    DistributionQuartermaster,
    /// Pick a member on the party list and pass the leadership to them.
    ChangeLeader,
    /// Pick a member on the party list and remove them from the party.
    RemoveMember,
    /// Swap two rows of the party list.
    Rearrange,
    /// Pick the member to focus-target on the party list.
    Focus,
    /// Open the Alliance rows. The row is lit only with a target.
    Alliance,
    /// Ask the targeted party leader to form an alliance.
    AllianceForm,
    /// Dissolve the alliance: sends the captured c2s 0x070 with the alliance kind
    /// (docs/level-sync-party-20261222.md) and returns to the Party rows.
    AllianceDissolve,
    /// The Dissolve row of a party leader that does not lead the alliance:
    /// sends c2s 0x06F with the alliance kind and stays on the row.
    AllianceLeave,
    /// The Level Sync row. It opens the member window, or the removal question
    /// while a member is the designee (the row then reads 'Lvl. Sync Off').
    LevelSync,
    /// Ask for the party id and open the Member List window.
    MemberList,
    /// Open the list of characters asking to join.
    ViewRequest,
    /// Accept or decline the pending party or alliance invitation.
    AnswerInvitation { accept: bool },
    /// Raise or lower the seek-party flag (solo Seek Party row).
    SeekParty,
    /// Raise or lower the autogroup flag (solo Autogroup row).
    AutoGroup,
    /// Raise or lower request acceptance mode (Request row, every role).
    Request,
    /// Open the list of party invitation alert sounds.
    AlarmType,
    /// A row of the alert sound list, OFF or 1 to 7.
    AlarmTypeSelect(u8),
    /// Search the region for characters seeking parties.
    FindMember,
    /// Open the list of party search languages.
    Languages,
    /// A row of the language list, by its mask bit.
    LanguageSelect(u8),
}

/// The language list's mask while it is open. Leaving the list sends the mask
/// when it differs from the one at entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PartyLanguagesEdit {
    pub entry: u8,
    pub mask: u8,
}

/// What the member picked on the party list receives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartyPickAction {
    ChangeLeader,
    RemoveMember,
    /// Give the picked member the party's treasure.
    Quartermaster,
    /// Swap two rows of the party list.
    Rearrange,
    /// Focus-target the picked member.
    Focus,
}

impl PartyPickAction {
    /// The reference closed the menus for these picks.
    pub fn closes_menus(self) -> bool {
        matches!(self, Self::Rearrange | Self::Focus)
    }
}

/// The Level Sync window and its Yes/No question
/// (docs/level-sync-party-20261222.md).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LevelSyncState {
    /// The lit row of the member window.
    pub cursor: usize,
    /// The question on show. A removal opens it with no window behind.
    pub question: Option<LevelSyncQuestion>,
    /// Set by Yes; the party command owner sends and closes the menu.
    pub submit: bool,
    /// The zone this opened in. A zone change closes it.
    pub zone_generation: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LevelSyncQuestion {
    /// The designee the command names.
    pub name: String,
    /// Remove the sync instead of starting one.
    pub remove: bool,
    /// 0 is Yes and 1 is No. It opens on No.
    pub choice: usize,
}

impl LevelSyncQuestion {
    pub const NO: usize = 1;

    pub fn new(name: String, remove: bool) -> Self {
        Self {
            name,
            remove,
            choice: Self::NO,
        }
    }

    pub fn text(&self) -> String {
        if self.remove {
            format!("Remove your level synchronization with {}?", self.name)
        } else {
            format!("Synchronize your level with that of {}?", self.name)
        }
    }
}

impl LevelSyncState {
    /// Whether the member window is drawn: always, except for a removal.
    pub fn shows_window(&self) -> bool {
        !self.question.as_ref().is_some_and(|q| q.remove)
    }
}

/// The question Autogroup asks before it turns on over stored join requests
/// (docs/charts/party-menu-actions.md#autogroup-when-solo).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AutoGroupQuestion {
    /// 0 = Yes, 1 = No.
    pub choice: usize,
    /// Enter chose a pill. The party command owner then sends.
    pub answered: bool,
    /// The zone the question opened in. A zone change drops it.
    pub zone_generation: u64,
}

impl AutoGroupQuestion {
    pub const YES: usize = 0;
    pub const NO: usize = 1;

    pub fn new(zone_generation: u64) -> Self {
        Self {
            choice: Self::NO,
            answered: false,
            zone_generation,
        }
    }
}

/// The cursor on the own party's list while a [`PartyPickAction`] waits for a
/// member. It opens on the player's row, or where
/// [`PartyMemberPick::start_on`] puts it, and follows the drawn row order. Enter
/// marks it confirmed; the party command owner then acts on it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartyMemberPick {
    pub action: PartyPickAction,
    /// The own party's rows when the picker opened, the player first.
    pub rows: Vec<u32>,
    pub row: usize,
    /// The zone the picker opened in. A zone change closes it.
    pub zone_generation: u64,
    pub confirmed: bool,
    /// The row Rearrange's first pick marked.
    pub mark: Option<usize>,
}

impl PartyMemberPick {
    pub fn open_with_rows(action: PartyPickAction, snap: &SceneSnapshot, rows: Vec<u32>) -> Self {
        Self {
            action,
            rows,
            row: 0,
            zone_generation: snap.zone_generation,
            confirmed: false,
            mark: None,
        }
    }

    /// Puts the Chg. Leader, Rmv. Member and Quartermaster cursor on `target` when it is one
    /// of the rows, else it stays on the first row
    /// (docs/charts/party-menu-actions.md#change-leader-and-remove-member).
    /// The start row of Rearrange and Focus was not read.
    pub fn start_on(&mut self, target: Option<u32>) {
        if !matches!(
            self.action,
            PartyPickAction::ChangeLeader
                | PartyPickAction::RemoveMember
                | PartyPickAction::Quartermaster
        ) {
            return;
        }
        if let Some(row) = self.rows.iter().position(|&id| Some(id) == target) {
            self.row = row;
        }
    }

    /// Takes a confirmed Rearrange pick. The first marks a row and the second
    /// swaps the two; the own row is neither. Returns whether rows moved.
    pub fn pick_swap(&mut self, self_id: Option<u32>) -> bool {
        self.confirmed = false;
        if self.member().is_none() || self.member() == self_id {
            return false;
        }
        match self.mark {
            None => self.mark = Some(self.row),
            // A second pick of the marked row was not observed.
            Some(mark) if mark == self.row => {}
            Some(mark) => {
                self.rows.swap(mark, self.row);
                self.mark = None;
                return true;
            }
        }
        false
    }

    /// The member on the marked row.
    pub fn marked_member(&self) -> Option<u32> {
        self.mark.and_then(|mark| self.rows.get(mark).copied())
    }

    /// Moves the cursor one row down or up. It wraps at either end.
    pub fn step(&mut self, down: bool) {
        let count = self.rows.len();
        if count == 0 {
            return;
        }
        self.row = if down {
            (self.row + 1) % count
        } else {
            (self.row + count - 1) % count
        };
    }

    /// The member under the cursor.
    pub fn member(&self) -> Option<u32> {
        self.rows.get(self.row).copied()
    }

    /// False once the own party's rows or the zone differ from those the
    /// picker opened on. A disconnect clears the party table, so it also ends
    /// the picker here.
    pub fn applies_to_rows(&self, snap: &SceneSnapshot, rows: &[u32]) -> bool {
        snap.zone_generation == self.zone_generation && rows == self.rows
    }
}

/// The questions Options asks before it changes a set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EquipSetAsk {
    UseCurrent,
    Paste,
    Delete,
}

impl EquipSetAsk {
    /// The question text the reference showed for each option.
    pub fn question(self) -> &'static str {
        match self {
            Self::UseCurrent => "Proceed with overwriting this set with your current equipment?",
            Self::Paste => {
                "Performing this action will overwrite the current set with a new one. Proceed?"
            }
            Self::Delete => "Truly delete this set?",
        }
    }
}

/// The book Options question the reference asks before Paste or Delete.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MacroBookAsk {
    Paste,
    Delete,
}

impl MacroBookAsk {
    /// The Yes/No question text, from ROM/165/72.DAT (survey-8409-c r77, r87).
    pub fn question(self) -> &'static str {
        match self {
            Self::Paste => "This macro book will be overwritten. Do you still wish to paste?",
            Self::Delete => "Do you really wish to delete this macro book?",
        }
    }

    /// The question for a whole macro set: entries 237 and 238 of the notice table.
    pub fn set_question(self) -> &'static str {
        match self {
            Self::Paste => "This macro set will be overwritten. Do you still wish to paste?",
            Self::Delete => "Do you really wish to delete this macro set?",
        }
    }
}

/// The open results window. Row 0 is the title row; player rows follow.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SearchResultsFocus {
    pub cursor: usize,
    /// Opened with no Search rows behind the window, so the Search rows stay
    /// hidden. Escape closes the window to its parent level, or to the world
    /// when it has none.
    pub direct: bool,
    /// The window is the Mute List, whose rows open a Delete option.
    pub mute_list: bool,
    /// The Mute List's Delete option or its question, while one is up.
    pub removal: Option<MuteRemoval>,
    /// The window is the View Request list.
    pub requests: bool,
    /// The window stands on the Party level, whose rows stay drawn.
    pub over_party: bool,
    /// The window is the Find Member search.
    pub seekers: bool,
    /// The window lists the members of a Unity, opened from Unity Lists.
    pub unity: bool,
    /// A player row's Options box or its question, while one is up.
    pub row_option: Option<RowOption>,
    /// The query the window was opened for and still waits on. The window
    /// draws its empty frame until the answer arrives.
    pub awaiting: Option<u64>,
}

/// A player row's flow: the Options box, then the question of its Clear
/// History row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowOption {
    Rows(RowOptions),
    ClearHistory { yes: bool },
}

/// An open Options box and its cursor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RowOptions {
    pub about: OptionsAbout,
    pub cursor: usize,
}

/// The player an Options box is about, which decides its rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OptionsAbout {
    /// A sender on the View Request list.
    Requester,
    Own,
    PartyMember,
    Other,
}

/// What a row of an Options box does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowAction {
    Tell,
    Request,
    CancelRequest,
    SendMessage,
    Invite,
    DeleteRequest,
    ClearHistory,
}

/// The Mute List's row flow: the Options box, then its question.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MuteRemoval {
    Options,
    Confirm { yes: bool },
}

/// The cursor of a list that scrolls, and the first row it draws. The cursor
/// stops at the first and last rows. It scrolls the list only when it leaves
/// the drawn rows, so the cursor row stays at the bottom after a scroll down.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ListFocus {
    pub cursor: usize,
    pub top: usize,
}

impl ListFocus {
    /// The focus after one Down or Up press in a list of `len` rows.
    pub fn step(self, down: bool, len: usize) -> Self {
        let last = len.saturating_sub(1);
        let cursor = if down {
            (self.cursor + 1).min(last)
        } else {
            self.cursor.saturating_sub(1)
        };
        let top = if cursor < self.top {
            cursor
        } else if cursor >= self.top + AREA_VISIBLE_ROWS {
            cursor + 1 - AREA_VISIBLE_ROWS
        } else {
            self.top
        };
        Self { cursor, top }
    }
}

/// A region's zone list, open over the area list.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ZoneListFocus {
    /// The region's index in the Search area table's `regions` (`hud::player_search::SearchAreas`).
    pub region: usize,
    pub list: ListFocus,
}
