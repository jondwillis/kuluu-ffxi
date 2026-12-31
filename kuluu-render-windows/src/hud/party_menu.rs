//! The Party submenu of Commands: one row table per party role.
//!
//! The row sets, their order, the dim state and the help text come from
//! reference observations (docs/party-menu-observations.json). A row whose
//! result is not implemented has [`PartyIntent::Unobserved`] and does nothing.
//!
//! The input code records the chosen row's intent on the menu stack. The
//! party command owner takes it from there and acts on it. Chg. Leader,
//! Rmv. Member, Rearrange and Focus open a [`PartyMemberPick`] on the party
//! list first.
//!
//! [`PartyRowOrder`] holds what Rearrange changed. Rearrange and Focus
//! behaviour: docs/menu-observations-party-search-concierge-gamepad-implement-084c-w261-20261225.json.

use bevy::prelude::*;
use kuluu_snapshot::SceneSnapshot;

use kuluu_render_ui::input_mode::{InputMode, MenuKind};
pub use kuluu_render_ui::menu_nav::{
    AutoGroupQuestion, LevelSyncQuestion, LevelSyncState, PartyIntent, PartyLanguagesEdit,
    PartyMemberPick, PartyPickAction, PartyRole,
};

/// The config word bits the solo Party rows read: seek party (raised by
/// Seek Party) and autogroup (raised by Autogroup).
const SEEK_FLAG: u32 = 0x0000_0001;
pub const AUTO_PARTY_FLAG: u32 = 0x0000_8000;
/// Request acceptance mode (Party > Request).
const REQUEST_FLAG: u32 = 0x2000_0000;

/// Keeps an open Party submenu consistent with the party table.
pub struct PartyMenuPlugin;

impl Plugin for PartyMenuPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PartyMenuMemory>()
            .init_resource::<PartyRowOrder>()
            .init_resource::<super::menu::DynamicMenu>()
            .add_systems(
                Update,
                (
                    project_party_config_flags
                        .in_set(crate::hud::command_menu::CommandMenuContextSet)
                        .before(super::menu::update_main_menu)
                        .before(super::menu::refresh_dynamic_menu_rows)
                        .before(super::menu_help_bar::MenuHelpContentSet)
                        .before(crate::hud::command_menu::CommandMenuMemorySet),
                    close_party_menu_on_role_change,
                    follow_party_membership.before(super::party_frame::PartyFrameSet),
                    remember_party_row
                        .in_set(crate::hud::command_menu::CommandMenuMemorySet)
                        .after(close_party_menu_on_role_change),
                    remember_party_list_row.in_set(crate::hud::command_menu::CommandMenuMemorySet),
                ),
            );
    }
}

/// Copies the seek and autogroup bits of the server's config word into the
/// menu model. The rows read them to choose between "Seek Party" and
/// "Play Solo" and between "Autogroup" and "Play Solo".
fn project_party_config_flags(
    scene: Option<Res<kuluu_render_core::snapshot::SceneState>>,
    mode: Option<Res<InputMode>>,
    values: Option<Res<super::config_page::ConfigFieldValues>>,
    mut dynamic: ResMut<super::menu::DynamicMenu>,
) {
    let alarm = values.as_ref().map_or(0, |values| {
        values.get_or(super::config_page::ConfigKey::PARTY_INVITATION_SOUND, 0)
    });
    if dynamic.party_alarm != alarm {
        dynamic.party_alarm = alarm;
    }
    let languages = match mode.as_deref() {
        Some(InputMode::Menu(stack)) => stack.party_languages.map(|edit| edit.mask),
        _ => None,
    }
    .unwrap_or(0);
    if dynamic.party_languages != languages {
        dynamic.party_languages = languages;
    }
    let scene_synced = scene
        .as_ref()
        .is_some_and(|scene| level_sync_designee(&scene.snapshot).is_some());
    let word = scene
        .and_then(|scene| scene.snapshot.config_word)
        .unwrap_or(0);
    let seek = word & SEEK_FLAG != 0;
    let auto_party = word & AUTO_PARTY_FLAG != 0;
    if dynamic.party_seek != seek {
        dynamic.party_seek = seek;
    }
    if dynamic.party_auto_party != auto_party {
        dynamic.party_auto_party = auto_party;
    }
    let synced = scene_synced;
    if dynamic.party_level_synced != synced {
        dynamic.party_level_synced = synced;
    }
    let request = word & REQUEST_FLAG != 0;
    if dynamic.party_request != request {
        dynamic.party_request = request;
    }
}

/// A Party submenu opened under one role closes when the role changes. Its
/// rows belong to the old role, so the menu returns to the list below it.
/// A change between the two leader roles keeps the menu open on the same row:
/// the reference leader who removed the last member kept the Party rows.
fn close_party_menu_on_role_change(
    scene: Option<Res<kuluu_render_core::snapshot::SceneState>>,
    mode: Option<ResMut<InputMode>>,
) {
    let (Some(scene), Some(mut mode)) = (scene, mode) else {
        return;
    };
    let role = PartyRole::of(&scene.snapshot);
    let InputMode::Menu(stack) = &*mode else {
        return;
    };
    let Some(stale) = stack
        .levels
        .iter()
        .position(|level| matches!(level.kind, MenuKind::Party(open) if open != role))
    else {
        return;
    };
    let InputMode::Menu(stack) = &mut *mode else {
        return;
    };
    let level = &mut stack.levels[stale];
    if matches!(level.kind, MenuKind::Party(open) if open.is_leader() && role.is_leader()) {
        level.kind = MenuKind::Party(role);
        return;
    }
    while stack.levels.len() > stale && stack.pop() {}
}

/// The order Party > Rearrange gave the own party's list, the player first.
/// It is client-local: no packet carries it. Empty draws the server's order.
/// A join or a leave edits it, as the reference did
/// (docs/parity-scorecard/party.json), and the `<pN>` tokens read it.
#[derive(Resource, Default, Debug, Clone, PartialEq, Eq)]
pub struct PartyRowOrder(pub Vec<u32>);

impl PartyRowOrder {
    /// The sort key of a member. One outside the order sorts after it.
    pub fn position(&self, id: u32) -> usize {
        self.0
            .iter()
            .position(|&member| member == id)
            .unwrap_or(usize::MAX)
    }

    /// The order after a membership change to `rows`: a member who left drops
    /// out and one who joined goes to the end. `None` when nothing changes; an
    /// empty order stays empty, and no rows end it.
    fn followed(&self, rows: &[u32]) -> Option<Vec<u32>> {
        if self.0.is_empty() {
            return None;
        }
        let mut next: Vec<u32> = self
            .0
            .iter()
            .copied()
            .filter(|id| rows.contains(id))
            .collect();
        if !next.is_empty() {
            next.extend(rows.iter().copied().filter(|id| !self.0.contains(id)));
        }
        (next != self.0).then_some(next)
    }
}

/// The own party's members on the rows the list draws.
pub fn drawn_party_rows(snap: &SceneSnapshot, order: &PartyRowOrder) -> Vec<u32> {
    let mut rows = super::party_frame::own_party_rows(&snap.party, snap.self_char_id);
    rows.sort_by_key(|&id| order.position(id));
    rows
}

/// Edits the player's order as members join and leave. Without a self id, as
/// after a disconnect, the order ends.
fn follow_party_membership(
    scene: Option<Res<kuluu_render_core::snapshot::SceneState>>,
    mut order: ResMut<PartyRowOrder>,
) {
    let Some(scene) = scene else {
        return;
    };
    let rows =
        super::party_frame::own_party_rows(&scene.snapshot.party, scene.snapshot.self_char_id);
    if let Some(next) = order.followed(&rows) {
        order.0 = next;
    }
}

/// The row each Party row set was last left on. The reference reopened the
/// Party rows on the last row used (docs/party-menu-observations.json
/// `cursor_memory` and `member_picker.reopen`).
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct PartyMenuMemory {
    rows: [usize; 3],
    alarm: usize,
    languages: usize,
}

impl PartyMenuMemory {
    /// The row a Party menu of `role` opens on.
    pub fn row(&self, role: PartyRole) -> usize {
        self.rows[role.memory_slot()].min(role.rows().len().saturating_sub(1))
    }

    fn set(&mut self, role: PartyRole, row: usize) {
        self.rows[role.memory_slot()] = row;
    }

    /// The row an Alarm Type or Languages list opens on.
    pub fn list_row(&self, kind: MenuKind) -> usize {
        match kind {
            MenuKind::PartyAlarmType => self.alarm,
            MenuKind::PartyLanguages => self.languages,
            _ => 0,
        }
    }

    fn set_list_row(&mut self, kind: MenuKind, row: usize) {
        match kind {
            MenuKind::PartyAlarmType => self.alarm = row,
            MenuKind::PartyLanguages => self.languages = row,
            _ => {}
        }
    }
}

/// Records the row of an open Alarm Type or Languages list; the list reopens
/// on it (`common.cursor_memory` of the submenu observations).
fn remember_party_list_row(mode: Option<Res<InputMode>>, mut memory: ResMut<PartyMenuMemory>) {
    let Some(InputMode::Menu(stack)) = mode.as_deref() else {
        return;
    };
    if let Some(level) = stack.levels.last() {
        if matches!(
            level.kind,
            MenuKind::PartyAlarmType | MenuKind::PartyLanguages
        ) && memory.list_row(level.kind) != level.cursor
        {
            memory.set_list_row(level.kind, level.cursor);
        }
    }
}

/// Restores the remembered row when a Party level appears and records the
/// row while it stays on the stack. A level pushed above it, such as the
/// treasure method list, keeps the Party level and its row.
fn remember_party_row(
    mode: Option<ResMut<InputMode>>,
    mut memory: ResMut<PartyMenuMemory>,
    mut was_open: Local<bool>,
) {
    let Some(mut mode) = mode else {
        return;
    };
    let open = match mode.bypass_change_detection() {
        InputMode::Menu(stack) => {
            stack
                .levels
                .iter()
                .enumerate()
                .find_map(|(index, level)| match level.kind {
                    MenuKind::Party(role) => Some((index, role, level.cursor)),
                    _ => None,
                })
        }
        _ => None,
    };
    let Some((index, role, cursor)) = open else {
        *was_open = false;
        return;
    };
    let opened = !std::mem::replace(&mut *was_open, true);
    if opened && cursor == 0 {
        let restored = memory.row(role);
        if restored != 0 {
            if let InputMode::Menu(stack) = &mut *mode {
                stack.levels[index].cursor = restored;
            }
        }
        return;
    }
    memory.set(role, cursor);
}

/// The Party row tables of a [`PartyRole`]. The tables are hud data, so the
/// role itself stays plain data.
pub trait PartyRoleRows: Sized {
    fn rows(self) -> &'static [PartyRow];
    fn labels(self) -> &'static [&'static str];
    fn row(self, index: usize) -> Option<&'static PartyRow>;
    /// The label a row draws with the server's seek and autogroup bits. On a
    /// solo player the Seek Party row reads "Play Solo" while seek is raised,
    /// and the Autogroup row reads "Play Solo" while autogroup is raised.
    fn label(
        self,
        index: usize,
        seek: bool,
        auto_party: bool,
        request: bool,
        synced: bool,
    ) -> &'static str;
}

impl PartyRoleRows for PartyRole {
    fn rows(self) -> &'static [PartyRow] {
        match self {
            Self::Solo => SOLO_ROWS,
            Self::Member => MEMBER_ROWS,
            Self::Leader => LEADER_ROWS,
            Self::LeaderAlone => LEADER_ALONE_ROWS,
            Self::AllianceLeader => ALLIANCE_LEADER_ROWS,
            Self::AlliancePartyLeader => ALLIANCE_PARTY_LEADER_ROWS,
        }
    }

    fn labels(self) -> &'static [&'static str] {
        match self {
            Self::Solo => &SOLO_LABELS,
            Self::Member => &MEMBER_LABELS,
            Self::Leader => &LEADER_LABELS,
            Self::LeaderAlone => &LEADER_ALONE_LABELS,
            Self::AllianceLeader => &LEADER_LABELS,
            Self::AlliancePartyLeader => &ALLIANCE_PARTY_LEADER_LABELS,
        }
    }

    fn row(self, index: usize) -> Option<&'static PartyRow> {
        self.rows().get(index)
    }

    fn label(
        self,
        index: usize,
        seek: bool,
        auto_party: bool,
        request: bool,
        synced: bool,
    ) -> &'static str {
        if synced
            && self
                .row(index)
                .is_some_and(|row| row.intent == PartyIntent::LevelSync)
        {
            return SYNC_OFF_LABEL;
        }
        if request
            && self
                .row(index)
                .is_some_and(|row| row.intent == PartyIntent::Request)
        {
            return STOP_REQUEST_LABEL;
        }
        match self {
            Self::Solo => solo_label(index, seek, auto_party),
            _ => self.labels().get(index).copied().unwrap_or(""),
        }
    }
}

/// Opens and checks a [`PartyMemberPick`] against the party list the hud draws.
pub trait PartyMemberPickRows: Sized {
    fn open(action: PartyPickAction, snap: &SceneSnapshot, order: &PartyRowOrder) -> Self;
    fn still_applies(&self, snap: &SceneSnapshot, order: &PartyRowOrder) -> bool;
}

impl PartyMemberPickRows for PartyMemberPick {
    fn open(action: PartyPickAction, snap: &SceneSnapshot, order: &PartyRowOrder) -> Self {
        Self::open_with_rows(action, snap, drawn_party_rows(snap, order))
    }

    fn still_applies(&self, snap: &SceneSnapshot, order: &PartyRowOrder) -> bool {
        self.applies_to_rows(snap, &drawn_party_rows(snap, order))
    }
}

/// The label of a solo Party row under the server's config word.
pub fn solo_label(index: usize, seek: bool, auto_party: bool) -> &'static str {
    match index {
        SOLO_SEEK_ROW if seek => PLAY_SOLO_LABEL,
        SOLO_AUTOGROUP_ROW if auto_party => PLAY_SOLO_LABEL,
        _ => SOLO_ROWS.get(index).map_or("", |row| row.label),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PartyRow {
    pub label: &'static str,
    pub help: &'static str,
    /// A row that is not enabled is drawn dim.
    pub enabled: bool,
    pub intent: PartyIntent,
}

const fn row(label: &'static str, help: &'static str) -> PartyRow {
    PartyRow {
        label,
        help,
        enabled: true,
        intent: PartyIntent::Unobserved,
    }
}

const fn labels<const N: usize>(rows: &[PartyRow]) -> [&'static str; N] {
    let mut out = [""; N];
    let mut i = 0;
    while i < N {
        out[i] = rows[i].label;
        i += 1;
    }
    out
}

const FIND_MEMBER: PartyRow = PartyRow {
    intent: PartyIntent::FindMember,
    ..row(
        "Find Member",
        "Search current region for characters who are seeking parties.",
    )
};
const MEMBER_LIST: PartyRow = PartyRow {
    intent: PartyIntent::MemberList,
    ..row("Member List", "View party member details.")
};
/// The Request row while request acceptance mode is on.
const STOP_REQUEST_LABEL: &str = "Stop Request";
const REQUEST: PartyRow = PartyRow {
    intent: PartyIntent::Request,
    ..row("Request", "Enter request acceptance mode.")
};
const VIEW_REQUEST: PartyRow = PartyRow {
    intent: PartyIntent::ViewRequest,
    ..row(
        "View Request",
        "Display players currently requesting to join.",
    )
};
const CHANGE_LEADER_HELP: &str = "Transfer leadership to another party member.";
const REMOVE_MEMBER_HELP: &str = "Remove member from party.";
const REARRANGE: PartyRow = PartyRow {
    intent: PartyIntent::Rearrange,
    ..row("Rearrange", "Rearrange the party list.")
};
const FOCUS: PartyRow = PartyRow {
    intent: PartyIntent::Focus,
    ..row("Focus", "Focus-target a party member.")
};

/// The solo Seek Party row.
const SOLO_SEEK_ROW: usize = 0;
/// The solo Autogroup row.
const SOLO_AUTOGROUP_ROW: usize = 4;
const PLAY_SOLO_LABEL: &str = "Play Solo";
/// The Level Sync row while a member is the designee.
const SYNC_OFF_LABEL: &str = "Lvl. Sync Off";
pub const SYNC_OFF_HELP: &str = "Remove your level synchronization.";

/// The Level Sync designee of the own party. The table also lists the other
/// alliance parties, whose syncs the own party cannot remove.
pub fn level_sync_designee(snap: &SceneSnapshot) -> Option<&kuluu_snapshot::PartyMember> {
    let own = snap
        .self_char_id
        .and_then(|id| snap.party.iter().find(|member| member.id == id))?;
    snap.party
        .iter()
        .find(|member| member.is_level_sync && member.party_no == own.party_no)
}

const SOLO_ROWS: &[PartyRow] = &[
    PartyRow {
        intent: PartyIntent::SeekParty,
        ..row("Seek Party", "Toggle party flag.")
    },
    FIND_MEMBER,
    REQUEST,
    VIEW_REQUEST,
    PartyRow {
        intent: PartyIntent::AutoGroup,
        ..row(
            "Autogroup",
            "Make yourself available for automatic party formation.",
        )
    },
    PartyRow {
        intent: PartyIntent::Languages,
        ..row("Languages", "Set party language.")
    },
    PartyRow {
        intent: PartyIntent::AlarmType,
        ..row(
            "Alarm Type",
            "Set audio alert for when you have been invited to a party.",
        )
    },
];

/// The Alarm Type list rows, OFF then sounds 1 to 7.
pub const ALARM_TYPE_LABELS: [&str; 8] = ["OFF", "1", "2", "3", "4", "5", "6", "7"];

/// The help line of an alert list row
/// (docs/party-submenu-observations-implement-084c-w13-20261223.json
/// `alarm_type`).
pub fn alarm_help(row: usize) -> String {
    match row {
        0 => "Turn off audio alerts for party invitations (default).".to_string(),
        sound => format!("Play sound {sound} when invited to a party."),
    }
}

/// A row of the party search language list
/// (docs/party-submenu-observations-implement-084c-w13-20261223.json
/// `languages`). `mask` is the bit the server keeps for it.
pub struct LanguageRow {
    pub label: &'static str,
    /// The letter drawn at the right of the row; none for Other.
    pub letter: &'static str,
    pub mask: u8,
    pub help: &'static str,
}

const fn language(
    label: &'static str,
    letter: &'static str,
    mask: u8,
    help: &'static str,
) -> LanguageRow {
    LanguageRow {
        label,
        letter,
        mask,
        help,
    }
}

pub const LANGUAGE_ROWS: [LanguageRow; 5] = [
    language("English", "E", 0x02, "Prefer English-speaking parties."),
    language("French", "F", 0x08, "Prefer French-speaking parties."),
    language("German", "G", 0x04, "Prefer German-speaking parties."),
    language("Japanese", "J", 0x01, "Prefer Japanese-speaking parties."),
    language(
        "Other",
        "",
        0x10,
        "Able to speak languages other than those listed above.",
    ),
];

pub const LANGUAGE_LABELS: [&str; 5] = [
    LANGUAGE_ROWS[0].label,
    LANGUAGE_ROWS[1].label,
    LANGUAGE_ROWS[2].label,
    LANGUAGE_ROWS[3].label,
    LANGUAGE_ROWS[4].label,
];

/// The help title over the language list.
pub const LANGUAGES_TITLE: &str = "Languages";

const MEMBER_ROWS: &[PartyRow] = &[
    MEMBER_LIST,
    REQUEST,
    VIEW_REQUEST,
    REARRANGE,
    FOCUS,
    PartyRow {
        intent: PartyIntent::Distribution,
        ..row("Distribution", "Check treasure distribution setting.")
    },
    PartyRow {
        intent: PartyIntent::Leave,
        ..row("Disband", "Leave party.")
    },
];

const LEADER_ROWS: &[PartyRow] = &[
    FIND_MEMBER,
    MEMBER_LIST,
    REQUEST,
    VIEW_REQUEST,
    PartyRow {
        intent: PartyIntent::Distribution,
        ..row("Distribution", "Set treasure distribution method.")
    },
    PartyRow {
        intent: PartyIntent::ChangeLeader,
        ..row("Chg. Leader", CHANGE_LEADER_HELP)
    },
    REARRANGE,
    FOCUS,
    PartyRow {
        intent: PartyIntent::RemoveMember,
        ..row("Rmv. Member", REMOVE_MEMBER_HELP)
    },
    PartyRow {
        intent: PartyIntent::Disband,
        ..row("Disband", "Disband party.")
    },
    PartyRow {
        intent: PartyIntent::Alliance,
        ..row("Alliance", "Form an alliance with another party.")
    },
    PartyRow {
        intent: PartyIntent::LevelSync,
        ..row(
            "Level Sync",
            "Synchronize the levels of all characters in a party to match that of a designated party member.",
        )
    },
];

/// The leader rows with no other member. The reference drew the two member
/// rows dim under their full names and kept their help text; Enter on a dim
/// row sent and printed nothing, as on Alliance
/// (docs/party-menu-observations.json `member_picker.after_kick`).
const LEADER_ALONE_ROWS: &[PartyRow; LEADER_ROWS.len()] = &{
    let mut rows = [LEADER_ROWS[0]; LEADER_ROWS.len()];
    let mut i = 0;
    while i < rows.len() {
        rows[i] = match LEADER_ROWS[i].intent {
            PartyIntent::ChangeLeader => PartyRow {
                enabled: false,
                ..row("Change Leader", CHANGE_LEADER_HELP)
            },
            PartyIntent::RemoveMember => PartyRow {
                enabled: false,
                ..row("Remove Member", REMOVE_MEMBER_HELP)
            },
            PartyIntent::Alliance => PartyRow {
                enabled: false,
                ..row("Alliance", "Form an alliance with another party.")
            },
            _ => LEADER_ROWS[i],
        };
        i += 1;
    }
    rows
};

/// The leader rows of the leading party of an alliance: the reference drew
/// Disband dim.
const ALLIANCE_LEADER_ROWS: &[PartyRow; LEADER_ROWS.len()] = &{
    let mut rows = [LEADER_ROWS[0]; LEADER_ROWS.len()];
    let mut i = 0;
    while i < rows.len() {
        rows[i] = match LEADER_ROWS[i].intent {
            PartyIntent::Disband => PartyRow {
                enabled: false,
                ..LEADER_ROWS[i]
            },
            _ => LEADER_ROWS[i],
        };
        i += 1;
    }
    rows
};

/// The leader rows of a party that another leader holds in an alliance: the
/// reference drew Disband dim and Dissolve in the Alliance row, which sent the
/// leave request with no list and no question.
const ALLIANCE_PARTY_LEADER_ROWS: &[PartyRow; LEADER_ROWS.len()] = &{
    let mut rows = [LEADER_ROWS[0]; LEADER_ROWS.len()];
    let mut i = 0;
    while i < rows.len() {
        rows[i] = match LEADER_ROWS[i].intent {
            PartyIntent::Disband => PartyRow {
                enabled: false,
                ..LEADER_ROWS[i]
            },
            PartyIntent::Alliance => PartyRow {
                intent: PartyIntent::AllianceLeave,
                ..row("Dissolve", "Dissolve current alliance with other party.")
            },
            _ => LEADER_ROWS[i],
        };
        i += 1;
    }
    rows
};

/// The leader's treasure method list. It replaces the Party rows.
pub const DISTRIBUTION_ROWS: &[PartyRow] = &[
    PartyRow {
        intent: PartyIntent::DistributionLottery,
        ..row(
            "Lottery",
            "Temporarily pool all treasure and have members cast lots over ownership of each item.",
        )
    },
    PartyRow {
        intent: PartyIntent::DistributionQuartermaster,
        ..row(
            "Quartermaster",
            "Select a representative to collect all treasure and to decide on ownership of each item.",
        )
    },
];

/// The Alliance rows, opened from the leader's Alliance row.
pub const ALLIANCE_ROWS: &[PartyRow] = &[
    PartyRow {
        intent: PartyIntent::AllianceForm,
        ..row("Form", "Form an alliance with another party.")
    },
    PartyRow {
        intent: PartyIntent::AllianceDissolve,
        ..row("Dissolve", "Dissolve current alliance with other party.")
    },
];

/// The rows that answer a pending invitation (reference window `prtyjoin`).
pub const INVITATION_ROWS: &[PartyRow] = &[
    PartyRow {
        intent: PartyIntent::AnswerInvitation { accept: true },
        ..row("Yes", "Accept invitation.")
    },
    PartyRow {
        intent: PartyIntent::AnswerInvitation { accept: false },
        ..row("No", "Decline invitation.")
    },
];

pub static INVITATION_LABELS: [&str; INVITATION_ROWS.len()] = labels(INVITATION_ROWS);

/// The frame title of the invitation rows.
pub const INVITATION_TITLE: &str = "Accept Invite?";

/// The help line over the invitation rows: it names the inviter on both rows
/// (format entries 0 and 1). `None` leaves the help of the row.
pub fn invitation_question(snapshot: &SceneSnapshot) -> Option<String> {
    let inviter = snapshot.party_invite.as_deref()?;
    Some(if snapshot.party_invite_alliance {
        format!("Form an alliance with {inviter}'s party?")
    } else {
        format!("Accept {inviter}'s invitation?")
    })
}

/// The menu that the Party row opens.
pub fn party_row_menu(snapshot: &SceneSnapshot) -> MenuKind {
    if snapshot.party_invite.is_some() {
        MenuKind::PartyInvitation
    } else {
        MenuKind::Party(PartyRole::of(snapshot))
    }
}

/// The help bar title of the Alliance rows. The list frame keeps "Party".
pub const ALLIANCE_TITLE: &str = "Alliance";

pub static ALLIANCE_LABELS: [&str; ALLIANCE_ROWS.len()] = labels(ALLIANCE_ROWS);

/// The reference dims a leader's Alliance row until a target is set.
pub fn row_needs_target(row: &PartyRow, has_target: bool) -> bool {
    row.intent == PartyIntent::Alliance && !has_target
}

/// The help bar title of the method list. The list frame keeps "Party".
pub const DISTRIBUTION_TITLE: &str = "Distribution";

pub static DISTRIBUTION_LABELS: [&str; DISTRIBUTION_ROWS.len()] = labels(DISTRIBUTION_ROWS);

static SOLO_LABELS: [&str; SOLO_ROWS.len()] = labels(SOLO_ROWS);
static MEMBER_LABELS: [&str; MEMBER_ROWS.len()] = labels(MEMBER_ROWS);
static LEADER_LABELS: [&str; LEADER_ROWS.len()] = labels(LEADER_ROWS);
static LEADER_ALONE_LABELS: [&str; LEADER_ROWS.len()] = labels(LEADER_ALONE_ROWS);
static ALLIANCE_PARTY_LEADER_LABELS: [&str; LEADER_ROWS.len()] = labels(ALLIANCE_PARTY_LEADER_ROWS);

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_snapshot::PartyMember;

    fn member(id: u32, leader: bool) -> PartyMember {
        PartyMember {
            id,
            act_index: 0,
            name: None,
            hp: 0,
            mp: 0,
            tp: 0,
            hp_pct: 0,
            mp_pct: 0,
            zone_no: 0,
            main_job: 0,
            main_job_lv: 0,
            sub_job: 0,
            sub_job_lv: 0,
            is_party_leader: leader,
            is_alliance_leader: false,
            party_no: 0,
            is_level_sync: false,
            in_mog_house: false,
        }
    }

    fn role(self_id: u32, party: Vec<PartyMember>) -> PartyRole {
        PartyRole::of(&SceneSnapshot {
            self_char_id: Some(self_id),
            party,
            ..Default::default()
        })
    }

    /// A pending invitation takes the place of the Party rows, and the help line
    /// names the inviter in the words of its kind.
    #[test]
    fn a_pending_invitation_opens_its_question_in_place_of_the_party_rows() {
        let mut snapshot = SceneSnapshot::default();
        assert!(matches!(party_row_menu(&snapshot), MenuKind::Party(_)));
        assert_eq!(invitation_question(&snapshot), None);
        snapshot.party_invite = Some("Launchtwo".into());
        assert_eq!(party_row_menu(&snapshot), MenuKind::PartyInvitation);
        assert_eq!(
            invitation_question(&snapshot).as_deref(),
            Some("Accept Launchtwo's invitation?")
        );
        snapshot.party_invite_alliance = true;
        assert_eq!(
            invitation_question(&snapshot).as_deref(),
            Some("Form an alliance with Launchtwo's party?")
        );
    }

    #[test]
    fn the_level_sync_designee_is_of_the_own_party() {
        let mut snap = SceneSnapshot {
            self_char_id: Some(1),
            party: vec![member(3, true), member(1, true), member(2, false)],
            ..Default::default()
        };
        snap.party[0].party_no = 1;
        snap.party[0].is_level_sync = true;
        assert!(level_sync_designee(&snap).is_none(), "another party's sync");
        snap.party[2].is_level_sync = true;
        assert_eq!(level_sync_designee(&snap).map(|m| m.id), Some(2));
    }

    #[test]
    fn a_role_change_closes_the_open_party_menu() {
        use kuluu_render_ui::input_mode::MenuStack;
        let mut app = App::new();
        app.add_plugins(PartyMenuPlugin);
        let mut scene = kuluu_render_core::snapshot::SceneState::default();
        scene.snapshot.self_char_id = Some(2);
        scene.snapshot.party = vec![member(1, true), member(2, false)];
        app.insert_resource(scene);
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Party(PartyRole::Member));
        stack.party_pick = Some(PartyMemberPick::open(
            PartyPickAction::RemoveMember,
            &app.world()
                .resource::<kuluu_render_core::snapshot::SceneState>()
                .snapshot,
            &Default::default(),
        ));
        app.insert_resource(InputMode::Menu(stack));

        let top = |app: &App| match app.world().resource::<InputMode>() {
            InputMode::Menu(stack) => stack.current().unwrap().kind,
            other => panic!("menu closed: {other:?}"),
        };
        app.update();
        assert_eq!(top(&app), MenuKind::Party(PartyRole::Member));

        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::SceneState>()
            .snapshot
            .party
            .truncate(1);
        app.update();
        assert_eq!(top(&app), MenuKind::Root);
        match app.world().resource::<InputMode>() {
            InputMode::Menu(stack) => assert!(stack.party_pick.is_none()),
            other => panic!("menu closed: {other:?}"),
        }
    }

    #[test]
    fn the_role_follows_the_party_table() {
        assert_eq!(role(1, vec![]), PartyRole::Solo);
        assert_eq!(role(1, vec![member(1, false)]), PartyRole::Solo);
        assert_eq!(
            role(1, vec![member(1, true)]),
            PartyRole::LeaderAlone,
            "a leader whose last member left keeps the leader rows"
        );
        assert_eq!(
            role(1, vec![member(1, true), member(2, false)]),
            PartyRole::Leader
        );
        assert_eq!(
            role(2, vec![member(1, true), member(2, false)]),
            PartyRole::Member
        );
    }

    #[test]
    fn an_alliance_dims_disband_and_gives_a_second_leader_dissolve() {
        let mut other = member(3, true);
        other.party_no = 1;
        let mut own = member(1, true);
        let party = |own: PartyMember| vec![own, member(2, false), other.clone()];
        assert_eq!(role(1, party(own.clone())), PartyRole::AlliancePartyLeader);
        own.is_alliance_leader = true;
        assert_eq!(role(1, party(own)), PartyRole::AllianceLeader);

        let find = |role: PartyRole, label: &str| {
            role.rows().iter().find(|row| row.label == label).copied()
        };
        for role in [PartyRole::AllianceLeader, PartyRole::AlliancePartyLeader] {
            assert!(!find(role, "Disband").expect("Disband").enabled);
        }
        assert!(find(PartyRole::AllianceLeader, "Alliance").is_some());
        let dissolve = find(PartyRole::AlliancePartyLeader, "Dissolve").expect("Dissolve row");
        assert_eq!(dissolve.intent, PartyIntent::AllianceLeave);
    }

    #[test]
    fn each_role_has_its_title_and_row_set() {
        assert_eq!(PartyRole::Solo.title(), "Party");
        assert_eq!(PartyRole::Member.title(), "Party");
        assert_eq!(PartyRole::Leader.title(), "Party Leader");
        assert_eq!(
            PartyRole::Member.labels(),
            [
                "Member List",
                "Request",
                "View Request",
                "Rearrange",
                "Focus",
                "Distribution",
                "Disband"
            ]
        );
        assert_eq!(
            PartyRole::Leader.labels(),
            [
                "Find Member",
                "Member List",
                "Request",
                "View Request",
                "Distribution",
                "Chg. Leader",
                "Rearrange",
                "Focus",
                "Rmv. Member",
                "Disband",
                "Alliance",
                "Level Sync"
            ]
        );
        assert_eq!(PartyRole::Solo.labels().len(), 7);
    }

    #[test]
    fn a_leader_alone_has_change_leader_and_remove_member_dim() {
        assert_eq!(PartyRole::LeaderAlone.title(), "Party Leader");
        let rows = PartyRole::LeaderAlone.rows();
        assert_eq!(rows.len(), LEADER_ROWS.len());
        let dim: Vec<_> = rows
            .iter()
            .filter(|row| !row.enabled)
            .map(|row| row.label)
            .collect();
        assert_eq!(dim, ["Change Leader", "Remove Member", "Alliance"]);
        assert_eq!(PartyRole::LeaderAlone.labels()[5], "Change Leader");
        assert_eq!(PartyRole::LeaderAlone.labels()[8], "Remove Member");
        assert_eq!(rows[8].help, "Remove member from party.");
        for (alone, leader) in rows.iter().zip(LEADER_ROWS) {
            if alone.enabled {
                assert_eq!(alone, leader, "the other rows are the leader rows");
            }
        }
    }

    fn menu_app(self_id: u32, party: Vec<PartyMember>) -> App {
        let mut app = App::new();
        app.add_plugins(PartyMenuPlugin);
        let mut scene = kuluu_render_core::snapshot::SceneState::default();
        scene.snapshot.self_char_id = Some(self_id);
        scene.snapshot.party = party;
        app.insert_resource(scene);
        app.insert_resource(InputMode::Menu(
            kuluu_render_ui::input_mode::MenuStack::root(),
        ));
        app
    }

    fn menu(app: &mut App) -> Mut<'_, kuluu_render_ui::input_mode::MenuStack> {
        Mut::map_unchanged(
            app.world_mut().resource_mut::<InputMode>(),
            |mode| match mode {
                InputMode::Menu(stack) => stack,
                other => panic!("menu closed: {other:?}"),
            },
        )
    }

    fn top_level(app: &mut App) -> (MenuKind, usize) {
        let level = menu(app).current().unwrap().clone();
        (level.kind, level.cursor)
    }

    #[test]
    fn removing_the_last_member_keeps_the_party_rows_on_the_same_row() {
        let mut app = menu_app(1, vec![member(1, true), member(2, false)]);
        menu(&mut app).push(MenuKind::Party(PartyRole::Leader));
        menu(&mut app).current_mut().unwrap().cursor = 8;
        app.update();
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::SceneState>()
            .snapshot
            .party
            .truncate(1);
        app.update();
        assert_eq!(
            top_level(&mut app),
            (MenuKind::Party(PartyRole::LeaderAlone), 8)
        );

        // A member who joins again restores the full leader rows.
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::SceneState>()
            .snapshot
            .party
            .push(member(3, false));
        app.update();
        assert_eq!(top_level(&mut app), (MenuKind::Party(PartyRole::Leader), 8));
    }

    #[test]
    fn the_party_rows_reopen_on_the_row_last_used() {
        let mut app = menu_app(1, vec![member(1, true), member(2, false)]);
        menu(&mut app).push(MenuKind::Party(PartyRole::Leader));
        app.update();
        assert_eq!(top_level(&mut app).1, 0, "first open lands on row 0");
        menu(&mut app).current_mut().unwrap().cursor = 5;
        app.update();
        menu(&mut app).pop();
        app.update();
        menu(&mut app).push(MenuKind::Party(PartyRole::Leader));
        app.update();
        assert_eq!(top_level(&mut app), (MenuKind::Party(PartyRole::Leader), 5));

        // A level above the Party rows keeps their row.
        menu(&mut app).push(MenuKind::PartyDistribution);
        app.update();
        menu(&mut app).pop();
        app.update();
        assert_eq!(top_level(&mut app).1, 5);

        // A closed menu reopens on the same row; each row set has its own.
        app.insert_resource(InputMode::World);
        app.update();
        app.insert_resource(InputMode::Menu(
            kuluu_render_ui::input_mode::MenuStack::root(),
        ));
        menu(&mut app).push(MenuKind::Party(PartyRole::Leader));
        app.update();
        assert_eq!(top_level(&mut app).1, 5);
        let memory = *app.world().resource::<PartyMenuMemory>();
        assert_eq!(memory.row(PartyRole::LeaderAlone), 5);
        assert_eq!(memory.row(PartyRole::Member), 0);
    }

    #[test]
    fn the_member_picker_follows_the_drawn_rows_and_wraps() {
        let mut snap = SceneSnapshot {
            self_char_id: Some(2),
            party: vec![member(1, true), member(2, false), member(3, false)],
            ..Default::default()
        };
        snap.party[0].act_index = 5;
        snap.party[2].act_index = 9;
        let mut pick =
            PartyMemberPick::open(PartyPickAction::RemoveMember, &snap, &Default::default());
        assert_eq!(
            pick.rows,
            [2, 1, 3],
            "the player first, then the drawn order"
        );
        assert_eq!(pick.member(), Some(2));
        pick.step(true);
        assert_eq!(pick.member(), Some(1));
        pick.step(true);
        pick.step(true);
        assert_eq!(pick.member(), Some(2), "Down wraps to the player");
        pick.step(false);
        assert_eq!(pick.member(), Some(3), "Up wraps to the last row");
    }

    #[test]
    fn the_member_picker_lapses_on_a_party_or_zone_change() {
        let mut snap = SceneSnapshot {
            self_char_id: Some(1),
            party: vec![member(1, true), member(2, false)],
            ..Default::default()
        };
        let order = PartyRowOrder::default();
        let pick = PartyMemberPick::open(PartyPickAction::ChangeLeader, &snap, &order);
        assert!(pick.still_applies(&snap, &order));
        snap.party[1].hp = 50;
        assert!(
            pick.still_applies(&snap, &order),
            "a vitals update keeps it"
        );
        snap.zone_generation += 1;
        assert!(!pick.still_applies(&snap, &order));
        snap.zone_generation -= 1;
        snap.party.truncate(1);
        assert!(!pick.still_applies(&snap, &order));
        snap.party.clear();
        snap.self_char_id = None;
        assert!(!pick.still_applies(&snap, &order), "a disconnect ends it");
    }

    #[test]
    fn a_rearranged_order_survives_vitals_joins_and_leaves() {
        let mut app = menu_app(1, vec![member(1, true), member(2, false), member(3, false)]);
        app.world_mut().resource_mut::<PartyRowOrder>().0 = vec![1, 3, 2];
        let drawn = |app: &App| {
            drawn_party_rows(
                &app.world()
                    .resource::<kuluu_render_core::snapshot::SceneState>()
                    .snapshot,
                app.world().resource::<PartyRowOrder>(),
            )
        };
        app.update();
        assert_eq!(drawn(&app), [1, 3, 2]);
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::SceneState>()
            .snapshot
            .party[1]
            .hp = 50;
        app.update();
        assert_eq!(drawn(&app), [1, 3, 2], "a vitals update keeps it");

        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::SceneState>()
            .snapshot
            .party
            .push(member(4, false));
        app.update();
        assert_eq!(drawn(&app), [1, 3, 2, 4], "a member who joins goes last");

        let left = app
            .world_mut()
            .resource_mut::<kuluu_render_core::snapshot::SceneState>()
            .snapshot
            .party
            .remove(2);
        app.update();
        assert_eq!(drawn(&app), [1, 2, 4], "a member who leaves drops out");

        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::SceneState>()
            .snapshot
            .party
            .insert(1, left);
        app.update();
        assert_eq!(drawn(&app), [1, 2, 4, 3], "a member who rejoins goes last");

        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::SceneState>()
            .snapshot
            .self_char_id = None;
        app.update();
        assert!(app.world().resource::<PartyRowOrder>().0.is_empty());
    }

    #[test]
    fn disband_differs_by_role_and_no_row_is_dim_for_a_party_of_two() {
        let disband = |role: PartyRole| {
            *role
                .rows()
                .iter()
                .find(|row| row.label == "Disband")
                .unwrap()
        };
        assert_eq!(disband(PartyRole::Member).help, "Leave party.");
        assert_eq!(disband(PartyRole::Member).intent, PartyIntent::Leave);
        assert_eq!(disband(PartyRole::Leader).help, "Disband party.");
        assert_eq!(disband(PartyRole::Leader).intent, PartyIntent::Disband);
        let dim: Vec<_> = [PartyRole::Solo, PartyRole::Member, PartyRole::Leader]
            .into_iter()
            .flat_map(|role| role.rows().iter().filter(|row| !row.enabled))
            .map(|row| row.label)
            .collect();
        assert!(dim.is_empty(), "{dim:?}");
    }

    #[test]
    fn the_alliance_row_is_dim_only_without_a_target() {
        let alliance = PartyRole::Leader.row(10).unwrap();
        assert_eq!(alliance.label, "Alliance");
        assert!(row_needs_target(alliance, false));
        assert!(!row_needs_target(alliance, true));
        let other = PartyRole::Leader.row(9).unwrap();
        assert!(!row_needs_target(other, false));
        assert_eq!(ALLIANCE_LABELS, ["Form", "Dissolve"]);
    }

    #[test]
    fn solo_seek_and_autogroup_labels_follow_the_config_word() {
        let role = PartyRole::Solo;
        assert_eq!(role.label(0, false, false, false, false), "Seek Party");
        assert_eq!(role.label(4, false, false, false, false), "Autogroup");
        assert_eq!(role.label(0, true, false, false, false), "Play Solo");
        assert_eq!(role.label(4, true, false, false, false), "Autogroup");
        assert_eq!(role.label(0, false, true, false, false), "Seek Party");
        assert_eq!(role.label(4, false, true, false, false), "Play Solo");
        assert_eq!(role.label(0, true, true, false, false), "Play Solo");
        assert_eq!(role.label(4, true, true, false, false), "Play Solo");
        let request_row = (0..role.rows().len())
            .find(|&i| role.row(i).unwrap().intent == PartyIntent::Request)
            .expect("the Request row has its intent");
        assert_eq!(
            role.label(request_row, false, false, false, false),
            "Request"
        );
        assert_eq!(
            role.label(request_row, false, false, true, false),
            "Stop Request"
        );
        for other in [PartyRole::Member, PartyRole::Leader, PartyRole::LeaderAlone] {
            let row = (0..other.rows().len())
                .find(|&i| other.row(i).unwrap().intent == PartyIntent::Request)
                .expect("every role has a Request row");
            assert_eq!(other.label(row, false, false, true, false), "Stop Request");
        }
        assert_eq!(role.label(1, true, true, false, false), "Find Member");
        assert_eq!(role.label(6, true, true, false, false), "Alarm Type");
        assert_eq!(role.row(0).unwrap().intent, PartyIntent::SeekParty);
        assert_eq!(role.row(4).unwrap().intent, PartyIntent::AutoGroup);
    }

    #[test]
    fn the_menu_reads_dynamic_party_labels() {
        use crate::hud::menu::{entries_for, entry_label, DynamicMenu};
        let kind = MenuKind::Party(PartyRole::Solo);
        let mut dynamic = DynamicMenu::default();
        assert_eq!(entry_label(kind, 0, &dynamic), "Seek Party");
        assert_eq!(entry_label(kind, 4, &dynamic), "Autogroup");
        dynamic.party_seek = true;
        dynamic.party_auto_party = true;
        assert_eq!(entry_label(kind, 0, &dynamic), "Play Solo");
        assert_eq!(entry_label(kind, 4, &dynamic), "Play Solo");
        assert_eq!(entry_label(kind, 1, &dynamic), "Find Member");
        let labels = entries_for(kind, false, &dynamic);
        assert_eq!(labels[0], "Play Solo");
        assert_eq!(labels[4], "Play Solo");
    }

    #[test]
    fn the_config_word_projects_the_party_flags() {
        let mut app = App::new();
        app.add_plugins(PartyMenuPlugin);
        let mut scene = kuluu_render_core::snapshot::SceneState::default();
        scene.snapshot.config_word = Some(0x0800_0001);
        app.insert_resource(scene);
        app.update();
        let dynamic = app.world().resource::<super::super::menu::DynamicMenu>();
        assert!(dynamic.party_seek);
        assert!(!dynamic.party_auto_party);

        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::SceneState>()
            .snapshot
            .config_word = Some(0x0000_8000);
        app.update();
        let dynamic = app.world().resource::<super::super::menu::DynamicMenu>();
        assert!(!dynamic.party_seek);
        assert!(dynamic.party_auto_party);
    }
    #[test]
    fn each_alert_row_has_its_help_line() {
        assert_eq!(
            alarm_help(0),
            "Turn off audio alerts for party invitations (default)."
        );
        assert_eq!(alarm_help(3), "Play sound 3 when invited to a party.");
    }

    #[test]
    fn a_list_reopens_on_its_last_row() {
        let mut memory = PartyMenuMemory::default();
        memory.set_list_row(MenuKind::PartyAlarmType, 5);
        memory.set_list_row(MenuKind::PartyLanguages, 1);
        assert_eq!(memory.list_row(MenuKind::PartyAlarmType), 5);
        assert_eq!(memory.list_row(MenuKind::PartyLanguages), 1);
    }
}
