//! The Options box at the upper right that Enter opens on a row of the View
//! Request list and of the Party Member List, and the Clear History question.
//!
//! The rows and their order are in
//! docs/two-client-social-paired-observations-20261201.json
//! (`party_request_receiver`) and
//! docs/two-client-party-filter-paired-observations-20261128.json
//! (`member-list-options`).

use bevy::prelude::*;

use super::menu_list::{self, MenuList, MenuListRow, MenuListSet};
use super::style::{self, space};
use super::yes_no_prompt::YesNoPrompt;
use kuluu_render_ui::input_mode::InputMode;
pub use kuluu_render_ui::menu_nav::{RequestOption, RowAction};

/// Title over the box.
pub const OPTIONS_TITLE: &str = "Options";
pub const CLEAR_QUESTION: &str = "Really reset request history?";

/// One row of an Options box.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OptionRow {
    pub action: RowAction,
    pub label: &'static str,
    pub help: &'static str,
    /// A dim row does nothing on Enter.
    pub enabled: bool,
}

const fn option(action: RowAction, label: &'static str, help: &'static str) -> OptionRow {
    OptionRow {
        action,
        label,
        help,
        enabled: true,
    }
}

const TELL: OptionRow = option(
    RowAction::Tell,
    "Tell",
    "Chat with selected character privately using \"Tell.\"",
);
/// An empty help line marks a row whose reference line is not yet read.
const SEND_MESSAGE: OptionRow = option(RowAction::SendMessage, "Send Message", "");
const INVITE: OptionRow = option(RowAction::Invite, "Invite", "");

/// The View Request list's rows.
pub const REQUEST_ROWS: [OptionRow; 5] = [
    TELL,
    option(RowAction::ClearHistory, "Clear History", ""),
    option(RowAction::DeleteRequest, "Delete Request", ""),
    SEND_MESSAGE,
    INVITE,
];

/// The Member List's rows. Send Message is drawn dim on a party member.
pub const MEMBER_ROWS: [OptionRow; 5] = [
    TELL,
    option(
        RowAction::Request,
        "Request",
        "Express desire to join another's party.",
    ),
    option(
        RowAction::CancelRequest,
        "Cancel Request",
        "Cancel request to join another's party.",
    ),
    OptionRow {
        enabled: false,
        ..SEND_MESSAGE
    },
    INVITE,
];

/// The open box: its rows and cursor, and whether it takes the keys (false
/// while the Clear History question is up).
pub fn open_box(mode: &InputMode) -> Option<(&'static [OptionRow], usize, bool)> {
    let InputMode::Menu(stack) = mode else {
        return None;
    };
    if let Some(cursor) = stack.member_options {
        if super::party_member_list::window_open(mode) {
            let cursor = usize::from(cursor).min(MEMBER_ROWS.len() - 1);
            return Some((&MEMBER_ROWS, cursor, true));
        }
    }
    if !super::player_search::holds_results_level(stack) {
        return None;
    }
    match stack.search_results?.request_option? {
        RequestOption::Rows { cursor } => {
            Some((&REQUEST_ROWS, cursor.min(REQUEST_ROWS.len() - 1), true))
        }
        RequestOption::ClearHistory { .. } => Some((&REQUEST_ROWS, 1, false)),
    }
}

/// True while a box stands where the menu rows were.
pub fn replaces_rows(stack: &kuluu_render_ui::input_mode::MenuStack) -> bool {
    stack.member_options.is_some()
        || stack
            .search_results
            .is_some_and(|focus| focus.request_option.is_some())
}

/// The help-bar line while a box is open.
pub fn help_line(mode: &InputMode) -> Option<&'static str> {
    let (rows, cursor, focused) = open_box(mode)?;
    Some(if focused { rows[cursor].help } else { "" })
}

pub struct RowOptionsPlugin {
    spawn_schedule: bevy::ecs::schedule::InternedScheduleLabel,
}

impl RowOptionsPlugin {
    /// `schedule` spawns the box; the host despawns `InGameEntity` roots.
    pub fn new(schedule: impl bevy::ecs::schedule::ScheduleLabel) -> Self {
        Self {
            spawn_schedule: schedule.intern(),
        }
    }
}

impl Plugin for RowOptionsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(self.spawn_schedule, spawn_box).add_systems(
            Update,
            (
                update_box.before(MenuListSet),
                update_clear_question.before(MenuListSet),
            ),
        );
    }
}

#[derive(Component)]
struct OptionsBox;
#[derive(Component)]
struct OptionsList;

fn spawn_box(mut commands: Commands) {
    let (list, mut body, fill, border) = menu_list::frame();
    body.width = Val::Percent(100.0);
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            OptionsBox,
            Node {
                position_type: PositionType::Absolute,
                top: space::BELOW_TOP_ROW.val(),
                right: space::MARGIN.val(),
                width: space::PANEL_WIDTH.val(),
                flex_direction: FlexDirection::Column,
                display: Display::None,
                ..default()
            },
            GlobalZIndex(style::WINDOW_Z + 1),
        ))
        .with_children(|panel| {
            style::spawn_title(panel, (), OPTIONS_TITLE);
            panel
                .spawn((OptionsList, list, body, fill, border))
                .with_children(|list| menu_list::spawn_slots(list, REQUEST_ROWS.len(), |_, _| {}));
        });
}

fn update_box(
    mode: Res<InputMode>,
    mut panel: Query<&mut Node, (With<OptionsBox>, Without<OptionsList>)>,
    mut lists: Query<(&mut MenuList, &mut Node), (With<OptionsList>, Without<OptionsBox>)>,
) {
    let open = open_box(&mode);
    let want = if open.is_some() {
        Display::Flex
    } else {
        Display::None
    };
    if let Ok(mut node) = panel.single_mut() {
        if node.display != want {
            node.display = want;
        }
    }
    let want = open.map(|(rows, cursor, focused)| MenuList {
        question: None,
        rows: rows
            .iter()
            .map(|row| MenuListRow {
                enabled: row.enabled,
                ..MenuListRow::pill(row.label)
            })
            .collect(),
        cursor: Some(cursor),
        focused,
    });
    for (mut list, mut node) in &mut lists {
        menu_list::present(&mut node, &mut list, want.clone());
    }
}

/// Shows the Clear History question in the shared prompt while it is up, and
/// clears only this question. The default choice is No.
fn update_clear_question(mode: Res<InputMode>, prompt: Option<ResMut<YesNoPrompt>>) {
    let Some(mut prompt) = prompt else {
        return;
    };
    let want = match &*mode {
        InputMode::Menu(stack) if super::player_search::holds_results_level(stack) => {
            match stack.search_results.and_then(|focus| focus.request_option) {
                Some(RequestOption::ClearHistory { yes }) => {
                    Some((CLEAR_QUESTION.to_owned(), usize::from(!yes)))
                }
                _ => None,
            }
        }
        _ => None,
    };
    let owned = prompt
        .0
        .as_ref()
        .is_some_and(|(question, _)| question == CLEAR_QUESTION);
    if want.is_some() {
        if prompt.0 != want {
            prompt.0 = want;
        }
    } else if owned {
        prompt.0 = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_render_ui::input_mode::{MenuKind, MenuStack};

    #[test]
    fn each_box_lists_five_rows_in_reference_order() {
        let labels = |rows: &[OptionRow]| rows.iter().map(|row| row.label).collect::<Vec<_>>();
        assert_eq!(
            labels(&REQUEST_ROWS),
            [
                "Tell",
                "Clear History",
                "Delete Request",
                "Send Message",
                "Invite"
            ]
        );
        assert_eq!(
            labels(&MEMBER_ROWS),
            [
                "Tell",
                "Request",
                "Cancel Request",
                "Send Message",
                "Invite"
            ]
        );
        assert!(!MEMBER_ROWS[3].enabled);
        assert!(REQUEST_ROWS.iter().all(|row| row.enabled));
    }

    #[test]
    fn the_member_box_needs_the_list_window_and_names_the_row_under_the_cursor() {
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Party(crate::hud::party_menu::PartyRole::Member));
        stack.member_options = Some(0);
        assert!(open_box(&InputMode::Menu(stack.clone())).is_none());
        stack.party_member_list = Some(0);
        assert_eq!(help_line(&InputMode::Menu(stack)), Some(TELL.help));
    }
}
