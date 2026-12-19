//! The Party submenu of Commands: one row table per party role.
//!
//! The row sets, their order, the dim state and the help text come from
//! reference observations (docs/party-menu-observations.json). A row whose
//! result is not implemented has [`PartyIntent::Unobserved`] and does nothing.
//!
//! The input code records the chosen row's intent on the menu stack. The
//! party command owner takes it from there and acts on it. Chg. Leader and
//! Rmv. Member open a [`PartyMemberPick`] on the party list first.

use bevy::prelude::*;
use kuluu_snapshot::SceneSnapshot;

use crate::input_mode::{InputMode, MenuKind};

/// The config word bits the solo Party rows read: seek party (raised by
/// Seek Party) and autogroup (raised by Autogroup).
const SEEK_FLAG: u32 = 0x0000_0001;
const AUTO_PARTY_FLAG: u32 = 0x0000_8000;

/// Keeps an open Party submenu consistent with the party table.
pub struct PartyMenuPlugin;

impl Plugin for PartyMenuPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PartyMenuMemory>()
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
                    remember_party_row
                        .in_set(crate::hud::command_menu::CommandMenuMemorySet)
                        .after(close_party_menu_on_role_change),
                ),
            );
    }
}

/// Copies the seek and autogroup bits of the server's config word into the
/// menu model. The rows read them to choose between "Seek Party" and
/// "Play Solo" and between "Autogroup" and "Play Solo".
fn project_party_config_flags(
    scene: Option<Res<crate::SceneState>>,
    mut dynamic: ResMut<super::menu::DynamicMenu>,
) {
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
}

/// A Party submenu opened under one role closes when the role changes. Its
/// rows belong to the old role, so the menu returns to the list below it.
/// A change between the two leader roles keeps the menu open on the same row:
/// the reference leader who removed the last member kept the Party rows.
fn close_party_menu_on_role_change(
    scene: Option<Res<crate::SceneState>>,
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

/// The row each Party row set was last left on. The reference reopened the
/// Party rows on the last row used (docs/party-menu-observations.json
/// `cursor_memory` and `member_picker.reopen`).
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct PartyMenuMemory {
    rows: [usize; 3],
}

impl PartyMenuMemory {
    /// The row a Party menu of `role` opens on.
    pub fn row(&self, role: PartyRole) -> usize {
        self.rows[role.memory_slot()].min(role.rows().len().saturating_sub(1))
    }

    fn set(&mut self, role: PartyRole, row: usize) {
        self.rows[role.memory_slot()] = row;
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
}

impl PartyRole {
    /// Reads the role from the published party table. A table that holds only
    /// the own character is a solo player unless its row carries the leader
    /// flag.
    pub fn of(snap: &SceneSnapshot) -> Self {
        let Some(own) = snap
            .self_char_id
            .and_then(|id| snap.party.iter().find(|member| member.id == id))
        else {
            return Self::Solo;
        };
        let has_company = snap
            .party
            .iter()
            .any(|member| member.id != own.id && member.party_no == own.party_no);
        match (has_company, own.is_party_leader) {
            (false, true) => Self::LeaderAlone,
            (false, false) => Self::Solo,
            (true, true) => Self::Leader,
            (true, false) => Self::Member,
        }
    }

    pub const fn is_leader(self) -> bool {
        matches!(self, Self::Leader | Self::LeaderAlone)
    }

    /// Both leader roles share one remembered row: their rows differ only in
    /// the dim state and labels of two rows.
    const fn memory_slot(self) -> usize {
        match self {
            Self::Solo => 0,
            Self::Member => 1,
            Self::Leader | Self::LeaderAlone => 2,
        }
    }

    /// The help bar title. The list frame shows "Party" for every role.
    pub const fn title(self) -> &'static str {
        match self {
            Self::Solo | Self::Member => "Party",
            Self::Leader | Self::LeaderAlone => "Party Leader",
        }
    }

    pub const fn rows(self) -> &'static [PartyRow] {
        match self {
            Self::Solo => SOLO_ROWS,
            Self::Member => MEMBER_ROWS,
            Self::Leader => LEADER_ROWS,
            Self::LeaderAlone => LEADER_ALONE_ROWS,
        }
    }

    pub const fn labels(self) -> &'static [&'static str] {
        match self {
            Self::Solo => &SOLO_LABELS,
            Self::Member => &MEMBER_LABELS,
            Self::Leader => &LEADER_LABELS,
            Self::LeaderAlone => &LEADER_ALONE_LABELS,
        }
    }

    pub fn row(self, index: usize) -> Option<&'static PartyRow> {
        self.rows().get(index)
    }

    /// The label a row draws with the server's seek and autogroup bits. On a
    /// solo player the Seek Party row reads "Play Solo" while seek is raised,
    /// and the Autogroup row reads "Play Solo" while autogroup is raised.
    pub fn label(self, index: usize, seek: bool, auto_party: bool) -> &'static str {
        match self {
            Self::Solo => solo_label(index, seek, auto_party),
            _ => self.labels().get(index).copied().unwrap_or(""),
        }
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
    /// A row of the method list. It returns to the Party rows; the reference
    /// sent nothing for either method while treasure was pooled.
    DistributionMethod,
    /// Pick a member on the party list and pass the leadership to them.
    ChangeLeader,
    /// Pick a member on the party list and remove them from the party.
    RemoveMember,
    /// Open the Alliance rows. The row is lit only with a target.
    Alliance,
    /// Ask the targeted party leader to form an alliance.
    AllianceForm,
    /// Dissolve the alliance. The request it sends was not observed.
    AllianceDissolve,
    /// Ask for the party id and open the Member List window.
    MemberList,
    /// Raise or lower the seek-party flag (solo Seek Party row).
    SeekParty,
    /// Raise or lower the autogroup flag (solo Autogroup row).
    AutoGroup,
}

/// What the member picked on the party list receives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartyPickAction {
    ChangeLeader,
    RemoveMember,
}

/// The cursor on the own party's list while Chg. Leader or Rmv. Member waits
/// for a member. It opens on the player's row and follows the drawn row
/// order. Enter marks it confirmed; the party command owner then sends the
/// command and closes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartyMemberPick {
    pub action: PartyPickAction,
    /// The own party's rows when the picker opened, the player first.
    pub rows: Vec<u32>,
    pub row: usize,
    /// The zone the picker opened in. A zone change closes it.
    pub zone_generation: u64,
    pub confirmed: bool,
}

impl PartyMemberPick {
    pub fn open(action: PartyPickAction, snap: &SceneSnapshot) -> Self {
        Self {
            action,
            rows: crate::hud::party_frame::own_party_rows(&snap.party, snap.self_char_id),
            row: 0,
            zone_generation: snap.zone_generation,
            confirmed: false,
        }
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
    pub fn still_applies(&self, snap: &SceneSnapshot) -> bool {
        snap.zone_generation == self.zone_generation
            && crate::hud::party_frame::own_party_rows(&snap.party, snap.self_char_id) == self.rows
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

const FIND_MEMBER: PartyRow = row(
    "Find Member",
    "Search current region for characters who are seeking parties.",
);
const MEMBER_LIST: PartyRow = PartyRow {
    intent: PartyIntent::MemberList,
    ..row("Member List", "View party member details.")
};
const REQUEST: PartyRow = row("Request", "Enter request acceptance mode.");
const VIEW_REQUEST: PartyRow = row(
    "View Request",
    "Display players currently requesting to join.",
);
const CHANGE_LEADER_HELP: &str = "Transfer leadership to another party member.";
const REMOVE_MEMBER_HELP: &str = "Remove member from party.";
const REARRANGE: PartyRow = row("Rearrange", "Rearrange the party list.");
const FOCUS: PartyRow = row("Focus", "Focus-target a party member.");

/// The solo Seek Party row.
const SOLO_SEEK_ROW: usize = 0;
/// The solo Autogroup row.
const SOLO_AUTOGROUP_ROW: usize = 4;
const PLAY_SOLO_LABEL: &str = "Play Solo";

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
    row("Languages", "Set party language."),
    row(
        "Alarm Type",
        "Set audio alert for when you have been invited to a party.",
    ),
];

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
    row(
        "Level Sync",
        "Synchronize the levels of all characters in a party to match that of a designated party member.",
    ),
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

/// The leader's treasure method list. It replaces the Party rows.
pub const DISTRIBUTION_ROWS: &[PartyRow] = &[
    PartyRow {
        intent: PartyIntent::DistributionMethod,
        ..row(
            "Lottery",
            "Temporarily pool all treasure and have members cast lots over ownership of each item.",
        )
    },
    PartyRow {
        intent: PartyIntent::DistributionMethod,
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

    #[test]
    fn a_role_change_closes_the_open_party_menu() {
        use crate::input_mode::MenuStack;
        let mut app = App::new();
        app.add_plugins(PartyMenuPlugin);
        let mut scene = crate::SceneState::default();
        scene.snapshot.self_char_id = Some(2);
        scene.snapshot.party = vec![member(1, true), member(2, false)];
        app.insert_resource(scene);
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Party(PartyRole::Member));
        stack.party_pick = Some(PartyMemberPick::open(
            PartyPickAction::RemoveMember,
            &app.world().resource::<crate::SceneState>().snapshot,
        ));
        app.insert_resource(InputMode::Menu(stack));

        let top = |app: &App| match app.world().resource::<InputMode>() {
            InputMode::Menu(stack) => stack.current().unwrap().kind,
            other => panic!("menu closed: {other:?}"),
        };
        app.update();
        assert_eq!(top(&app), MenuKind::Party(PartyRole::Member));

        app.world_mut()
            .resource_mut::<crate::SceneState>()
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
        let mut scene = crate::SceneState::default();
        scene.snapshot.self_char_id = Some(self_id);
        scene.snapshot.party = party;
        app.insert_resource(scene);
        app.insert_resource(InputMode::Menu(crate::input_mode::MenuStack::root()));
        app
    }

    fn menu(app: &mut App) -> Mut<'_, crate::input_mode::MenuStack> {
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
            .resource_mut::<crate::SceneState>()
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
            .resource_mut::<crate::SceneState>()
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
        app.insert_resource(InputMode::Menu(crate::input_mode::MenuStack::root()));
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
        let mut pick = PartyMemberPick::open(PartyPickAction::RemoveMember, &snap);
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
        let pick = PartyMemberPick::open(PartyPickAction::ChangeLeader, &snap);
        assert!(pick.still_applies(&snap));
        snap.party[1].hp = 50;
        assert!(pick.still_applies(&snap), "a vitals update keeps it");
        snap.zone_generation += 1;
        assert!(!pick.still_applies(&snap));
        snap.zone_generation -= 1;
        snap.party.truncate(1);
        assert!(!pick.still_applies(&snap));
        snap.party.clear();
        snap.self_char_id = None;
        assert!(!pick.still_applies(&snap), "a disconnect ends it");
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
        assert_eq!(role.label(0, false, false), "Seek Party");
        assert_eq!(role.label(4, false, false), "Autogroup");
        assert_eq!(role.label(0, true, false), "Play Solo");
        assert_eq!(role.label(4, true, false), "Autogroup");
        assert_eq!(role.label(0, false, true), "Seek Party");
        assert_eq!(role.label(4, false, true), "Play Solo");
        assert_eq!(role.label(0, true, true), "Play Solo");
        assert_eq!(role.label(4, true, true), "Play Solo");
        assert_eq!(role.label(1, true, true), "Find Member");
        assert_eq!(role.label(6, true, true), "Alarm Type");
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
        let mut scene = crate::SceneState::default();
        scene.snapshot.config_word = Some(0x0800_0001);
        app.insert_resource(scene);
        app.update();
        let dynamic = app.world().resource::<super::super::menu::DynamicMenu>();
        assert!(dynamic.party_seek);
        assert!(!dynamic.party_auto_party);

        app.world_mut()
            .resource_mut::<crate::SceneState>()
            .snapshot
            .config_word = Some(0x0000_8000);
        app.update();
        let dynamic = app.world().resource::<super::super::menu::DynamicMenu>();
        assert!(!dynamic.party_seek);
        assert!(dynamic.party_auto_party);
    }
}
