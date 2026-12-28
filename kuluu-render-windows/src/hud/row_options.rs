//! The Options box at the upper right that Enter opens on a player row of the
//! Search Results window, the View Request list and the Party Member List, and
//! the Clear History question.
//!
//! The rows, their order and their help lines are in
//! docs/search-result-options-observations-20261223.json.

use bevy::prelude::*;
use kuluu_snapshot::SceneSnapshot;

use super::menu_list::{self, MenuList, MenuListRow, MenuListSet};
use super::style::{self, space};
use super::yes_no_prompt::YesNoPrompt;
use kuluu_render_ui::input_mode::InputMode;
pub use kuluu_render_ui::menu_nav::{OptionsAbout, RowAction, RowOption, RowOptions};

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
const REQUEST: OptionRow = option(
    RowAction::Request,
    "Request",
    "Express desire to join another's party.",
);
const CANCEL_REQUEST: OptionRow = option(
    RowAction::CancelRequest,
    "Cancel Request",
    "Cancel request to join another's party.",
);
const CLEAR_HISTORY: OptionRow = option(
    RowAction::ClearHistory,
    "Clear History",
    "Delete request history.",
);
const DELETE_REQUEST: OptionRow = option(
    RowAction::DeleteRequest,
    "Delete Request",
    "Delete current request from history.",
);
const SEND_MESSAGE: OptionRow = option(
    RowAction::SendMessage,
    "Send Message",
    "Send friend a PlayOnline message.",
);
const INVITE: OptionRow = option(
    RowAction::Invite,
    "Invite",
    "Invite selected character to join your party.",
);

const ROW_COUNT: usize = 5;

/// The rows of the box about one player. The player's own row has Send
/// Message and Invite dim, and a party member's row has Invite dim.
pub fn option_rows(about: OptionsAbout) -> [OptionRow; ROW_COUNT] {
    if about == OptionsAbout::Requester {
        return [TELL, CLEAR_HISTORY, DELETE_REQUEST, SEND_MESSAGE, INVITE];
    }
    [
        TELL,
        REQUEST,
        CANCEL_REQUEST,
        OptionRow {
            enabled: about != OptionsAbout::Own,
            ..SEND_MESSAGE
        },
        OptionRow {
            enabled: about == OptionsAbout::Other,
            ..INVITE
        },
    ]
}

/// What one key did to an open box.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoxKey {
    /// The box stays open with this state.
    Open(RowOptions),
    Closed,
    /// An enabled row was confirmed.
    Picked(RowAction),
}

/// Applies one key to an open box. The cursor wraps; Enter on a dim row does
/// nothing.
pub fn box_key(
    options: RowOptions,
    key: &bevy::input::keyboard::Key,
    bindings: &kuluu_render_ui::keybinds::Bindings,
) -> BoxKey {
    use kuluu_render_ui::keybinds::Action;
    let at = |cursor: usize| {
        BoxKey::Open(RowOptions {
            cursor: cursor % ROW_COUNT,
            ..options
        })
    };
    if bindings.matches_logical(Action::NavCancel, key) {
        BoxKey::Closed
    } else if bindings.matches_logical(Action::NavDown, key) {
        at(options.cursor + 1)
    } else if bindings.matches_logical(Action::NavUp, key) {
        at(options.cursor + ROW_COUNT - 1)
    } else if bindings.matches_logical(Action::NavConfirm, key) {
        match option_rows(options.about).get(options.cursor) {
            Some(row) if row.enabled => BoxKey::Picked(row.action),
            _ => BoxKey::Open(options),
        }
    } else {
        BoxKey::Open(options)
    }
}

/// Who `name` is to the player, for a row outside the View Request list.
pub fn about_player(snapshot: &SceneSnapshot, name: &str) -> OptionsAbout {
    use super::player_search::{NameRelation, PartyNames};
    if snapshot.char_name.as_deref() == Some(name) {
        return OptionsAbout::Own;
    }
    match PartyNames::of(snapshot).relation(name) {
        NameRelation::Own => OptionsAbout::Own,
        NameRelation::Party => OptionsAbout::PartyMember,
        NameRelation::Other => OptionsAbout::Other,
    }
}

/// The open box, and whether it takes the keys (false while the Clear
/// History question is up).
pub fn open_box(mode: &InputMode) -> Option<(RowOptions, bool)> {
    let InputMode::Menu(stack) = mode else {
        return None;
    };
    if let Some(options) = stack.member_options {
        if super::party_member_list::window_open(mode) {
            return Some((options, true));
        }
    }
    if !super::player_search::holds_results_level(stack) {
        return None;
    }
    match stack.search_results?.row_option? {
        RowOption::Rows(options) => Some((options, true)),
        RowOption::ClearHistory { .. } => Some((
            RowOptions {
                about: OptionsAbout::Requester,
                cursor: 1,
            },
            false,
        )),
    }
}

/// True while a box stands where the menu rows were.
pub fn replaces_rows(stack: &kuluu_render_ui::input_mode::MenuStack) -> bool {
    stack.member_options.is_some()
        || stack
            .search_results
            .is_some_and(|focus| focus.row_option.is_some())
}

/// The help-bar line while a box is open.
pub fn help_line(mode: &InputMode) -> Option<&'static str> {
    let (options, focused) = open_box(mode)?;
    let row = option_rows(options.about).get(options.cursor).copied()?;
    Some(if focused { row.help } else { "" })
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
                .with_children(|list| menu_list::spawn_slots(list, ROW_COUNT, |_, _| {}));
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
    let want = open.map(|(options, focused)| MenuList {
        question: None,
        rows: option_rows(options.about)
            .iter()
            .map(|row| MenuListRow {
                enabled: row.enabled,
                ..MenuListRow::pill(row.label)
            })
            .collect(),
        cursor: Some(options.cursor),
        focused,
    });
    for (mut list, mut node) in &mut lists {
        menu_list::present(&mut node, &mut list, want.clone());
    }
}

/// Shows the request-history question in the shared prompt while Clear History
/// or Autogroup asks it, and clears only this question. The default choice is
/// No.
fn update_clear_question(mode: Res<InputMode>, prompt: Option<ResMut<YesNoPrompt>>) {
    let Some(mut prompt) = prompt else {
        return;
    };
    let want = match &*mode {
        InputMode::Menu(stack) if stack.autogroup_question.is_some() => stack
            .autogroup_question
            .map(|question| (CLEAR_QUESTION.to_owned(), question.choice)),
        InputMode::Menu(stack) if super::player_search::holds_results_level(stack) => {
            match stack.search_results.and_then(|focus| focus.row_option) {
                Some(RowOption::ClearHistory { yes }) => {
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
    fn each_box_lists_its_rows_and_dims_what_the_player_cannot_get() {
        let shown = |about| {
            option_rows(about)
                .iter()
                .map(|row| (row.label, row.enabled))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            shown(OptionsAbout::Requester),
            [
                ("Tell", true),
                ("Clear History", true),
                ("Delete Request", true),
                ("Send Message", true),
                ("Invite", true)
            ]
        );
        for (about, message, invite) in [
            (OptionsAbout::Other, true, true),
            (OptionsAbout::PartyMember, true, false),
            (OptionsAbout::Own, false, false),
        ] {
            assert_eq!(
                shown(about),
                [
                    ("Tell", true),
                    ("Request", true),
                    ("Cancel Request", true),
                    ("Send Message", message),
                    ("Invite", invite)
                ]
            );
        }
    }

    #[test]
    fn the_member_box_needs_the_list_window_and_names_the_row_under_the_cursor() {
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Party(crate::hud::party_menu::PartyRole::Member));
        stack.member_options = Some(RowOptions {
            about: OptionsAbout::Own,
            cursor: 0,
        });
        assert!(open_box(&InputMode::Menu(stack.clone())).is_none());
        stack.party_member_list = Some(0);
        assert_eq!(help_line(&InputMode::Menu(stack)), Some(TELL.help));
    }
}
