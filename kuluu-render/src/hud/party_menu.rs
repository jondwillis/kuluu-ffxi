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

/// Keeps an open Party submenu consistent with the party table.
pub struct PartyMenuPlugin;

impl Plugin for PartyMenuPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, close_party_menu_on_role_change);
    }
}

/// A Party submenu opened under one role closes when the role changes. Its
/// rows belong to the old role, so the menu returns to the list below it.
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
    if let InputMode::Menu(stack) = &mut *mode {
        while stack.levels.len() > stale && stack.pop() {}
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
}

impl PartyRole {
    /// Reads the role from the published party table. A table that holds only
    /// the own character is a solo player.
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
            (false, _) => Self::Solo,
            (true, true) => Self::Leader,
            (true, false) => Self::Member,
        }
    }

    /// The help bar title. The list frame shows "Party" for every role.
    pub const fn title(self) -> &'static str {
        match self {
            Self::Solo | Self::Member => "Party",
            Self::Leader => "Party Leader",
        }
    }

    pub const fn rows(self) -> &'static [PartyRow] {
        match self {
            Self::Solo => SOLO_ROWS,
            Self::Member => MEMBER_ROWS,
            Self::Leader => LEADER_ROWS,
        }
    }

    pub const fn labels(self) -> &'static [&'static str] {
        match self {
            Self::Solo => &SOLO_LABELS,
            Self::Member => &MEMBER_LABELS,
            Self::Leader => &LEADER_LABELS,
        }
    }

    pub fn row(self, index: usize) -> Option<&'static PartyRow> {
        self.rows().get(index)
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
const MEMBER_LIST: PartyRow = row("Member List", "View party member details.");
const REQUEST: PartyRow = row("Request", "Enter request acceptance mode.");
const VIEW_REQUEST: PartyRow = row(
    "View Request",
    "Display players currently requesting to join.",
);
const REARRANGE: PartyRow = row("Rearrange", "Rearrange the party list.");
const FOCUS: PartyRow = row("Focus", "Focus-target a party member.");

const SOLO_ROWS: &[PartyRow] = &[
    row("Seek Party", "Toggle party flag."),
    FIND_MEMBER,
    REQUEST,
    VIEW_REQUEST,
    row(
        "Autogroup",
        "Make yourself available for automatic party formation.",
    ),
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
        ..row("Chg. Leader", "Transfer leadership to another party member.")
    },
    REARRANGE,
    FOCUS,
    PartyRow {
        intent: PartyIntent::RemoveMember,
        ..row("Rmv. Member", "Remove member from party.")
    },
    PartyRow {
        intent: PartyIntent::Disband,
        ..row("Disband", "Disband party.")
    },
    PartyRow {
        enabled: false,
        ..row("Alliance", "Form an alliance with another party.")
    },
    row(
        "Level Sync",
        "Synchronize the levels of all characters in a party to match that of a designated party member.",
    ),
];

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

/// The help bar title of the method list. The list frame keeps "Party".
pub const DISTRIBUTION_TITLE: &str = "Distribution";

pub static DISTRIBUTION_LABELS: [&str; DISTRIBUTION_ROWS.len()] = labels(DISTRIBUTION_ROWS);

static SOLO_LABELS: [&str; SOLO_ROWS.len()] = labels(SOLO_ROWS);
static MEMBER_LABELS: [&str; MEMBER_ROWS.len()] = labels(MEMBER_ROWS);
static LEADER_LABELS: [&str; LEADER_ROWS.len()] = labels(LEADER_ROWS);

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
        assert_eq!(role(1, vec![member(1, true)]), PartyRole::Solo);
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
    fn disband_differs_by_role_and_only_alliance_is_dim() {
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
        assert_eq!(dim, ["Alliance"]);
    }
}
