//! Baseline presentation of the Mog House root menu, from the pinned
//! reference at 1280x720 (kuluu-next-zdd.28).
//!
//! The reference draws every row at once in a Commands-width column at the
//! lower left, above the chat log, with no title. The help bar names the
//! focused row. Input stays with the dialog input owner; this module reads the
//! snapshot frame and the `InputMode::Dialog` cursor and writes the shared
//! menu list only. Submenus of the Mog House menu keep their generic owners.

use bevy::ecs::schedule::{InternedScheduleLabel, ScheduleLabel};
use bevy::prelude::*;

use crate::hud::dialog::{mog_house_menu_frame, DialogChoiceButton, MogHouseMenuOwned};
use crate::hud::layout::{HudPlace, HudRegion};
use crate::hud::menu_list::{self, MenuList, MenuListRow, MenuListSet};
use crate::hud::style;
use crate::hud_hide::HudHidden;
use crate::input_mode::InputMode;
use crate::snapshot::SceneState;

/// Row slots. The observed root has seven rows; a longer frame is clipped.
pub const MOG_MENU_ROWS: usize = 8;

/// Help bar title and line of each observed row (14-down*.png). The Open Mog
/// row has the longer help title.
const ROW_HELP: [(&str, &str, &str); 8] = [
    (
        "Storage",
        "Storage",
        "Check all items in your Mog Safe and other storage systems.",
    ),
    ("Delivery Box", "Delivery Box", "Use the delivery system."),
    ("Change Jobs", "Change Jobs", "Change jobs."),
    ("Gardening", "Gardening", "Grow plants in flowerpots."),
    (
        "Layout",
        "Layout",
        "Rearrange the furniture in your Mog House.",
    ),
    (
        "Open Mog",
        "Open Mog House",
        "Open your Mog House to party and alliance members.",
    ),
    (
        "Close Mog",
        "Close Mog House",
        "Close your Mog House to visitors.",
    ),
    ("Remodel", "Remodel", "Change house style."),
];

/// Rows the reference drew dim in a house outside the player's home nation.
/// In a home nation house only Remodel was dim
/// (docs/mog-house-row-availability-observations.json).
const AWAY_DIM_ROWS: [&str; 3] = ["Layout", "Open Mog", "Remodel"];
const HOME_DIM_ROWS: [&str; 1] = ["Remodel"];

/// Help bar content for the focused Mog House menu row: title and line.
#[derive(Resource, Debug, Default, PartialEq)]
pub struct MogHouseMenuHelp(pub Option<(String, String)>);

/// Systems that present the Mog House root menu. Hosts order this set after
/// the system that reconciles `InputMode::Dialog` with the snapshot frame.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MogHouseMenuPresentationSet;

/// Presents the Mog House root menu for the baseline profile. Without it the
/// generic event frame owners present that frame.
pub struct MogHouseMenuPresentationPlugin {
    spawn_schedule: InternedScheduleLabel,
}

impl MogHouseMenuPresentationPlugin {
    /// `schedule` spawns the window; the host despawns `InGameEntity` roots.
    pub fn new(schedule: impl ScheduleLabel) -> Self {
        Self {
            spawn_schedule: schedule.intern(),
        }
    }
}

impl Plugin for MogHouseMenuPresentationPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<menu_list::MenuListPlugin>() {
            app.add_plugins(menu_list::MenuListPlugin);
        }
        app.init_resource::<MogHouseMenuOwned>()
            .init_resource::<MogHouseMenuHelp>()
            .add_systems(self.spawn_schedule, spawn_mog_house_menu)
            .add_systems(
                Update,
                update_mog_house_menu
                    .in_set(MogHouseMenuPresentationSet)
                    .before(MenuListSet)
                    .before(crate::hud::menu_help_bar::update_menu_help_bar),
            );
    }
}

#[derive(Component)]
pub struct MogHouseMenuWindow;

#[derive(Component)]
pub struct MogHouseMenuRow {
    pub slot: usize,
}

pub fn spawn_mog_house_menu(mut commands: Commands) {
    commands
        .spawn((
            crate::components::InGameEntity,
            MogHouseMenuWindow,
            // The window stands on the chat log and follows its top edge.
            HudPlace::at(HudRegion::AboveChat),
            menu_list::frame(),
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|window| {
            menu_list::spawn_slots(window, MOG_MENU_ROWS, |row, slot| {
                row.insert((
                    MogHouseMenuRow { slot },
                    DialogChoiceButton {
                        choice: slot as u32,
                    },
                ));
            });
        });
}

/// The rows of the menu, with the rows the reference drew dim disabled.
fn menu_rows(choices: &[String], cursor: Option<usize>, home_house: bool) -> MenuList {
    // Layout is dim while the house is open, which the Close Mog label shows.
    let open = choices.iter().any(|label| label == "Close Mog");
    let dim: &[&str] = if home_house && !open {
        &HOME_DIM_ROWS
    } else {
        &AWAY_DIM_ROWS
    };
    MenuList {
        question: None,
        rows: choices
            .iter()
            .take(MOG_MENU_ROWS)
            .map(|label| MenuListRow {
                enabled: !dim.contains(&label.as_str()),
                ..MenuListRow::new(label.as_str())
            })
            .collect(),
        cursor,
        focused: cursor.is_some(),
    }
}

fn row_help(label: &str) -> (String, String) {
    ROW_HELP
        .iter()
        .find(|(row, _, _)| *row == label)
        .map(|(_, title, line)| (title.to_string(), line.to_string()))
        .unwrap_or_else(|| (label.to_string(), String::new()))
}

fn update_mog_house_menu(
    state: Res<SceneState>,
    mode: Res<InputMode>,
    owned: Res<MogHouseMenuOwned>,
    hud_hidden: Option<Res<HudHidden>>,
    mut help: ResMut<MogHouseMenuHelp>,
    mut windows: Query<(&mut Node, &mut MenuList), With<MogHouseMenuWindow>>,
) {
    let snap = &state.snapshot;
    let hidden = hud_hidden.as_deref().is_some_and(HudHidden::any);
    let frame = snap.dialog.as_ref().filter(|dialog| {
        snap.delivery_box.is_none() && mog_house_menu_frame(dialog, Some(&owned), hidden)
    });
    let cursor = match &*mode {
        InputMode::Dialog(cursor) => Some(cursor.cursor as usize),
        _ => None,
    };
    let choices: &[String] = frame.map(|dialog| dialog.choices.as_slice()).unwrap_or(&[]);
    for (mut node, mut list) in &mut windows {
        let want = frame.map(|_| menu_rows(choices, cursor, snap.mog_house_in_home_nation()));
        menu_list::present(&mut node, &mut list, want);
    }

    let want_help = cursor
        .and_then(|cursor| choices.get(cursor))
        .map(|label| row_help(label));
    if help.0 != want_help {
        help.0 = want_help;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cursor_row_has_focus_and_the_dim_rows_are_disabled() {
        let choices: Vec<String> = ["Storage", "Layout"].map(String::from).into();
        let list = menu_rows(&choices, Some(1), false);
        assert_eq!(list.cursor, Some(1));
        assert!(list.focused);
        assert!(list.rows[0].enabled);
        assert!(!list.rows[1].enabled);
        assert!(!menu_rows(&choices, None, false).focused);
        assert!(menu_rows(&choices, Some(1), true).rows[1].enabled);
        let open: Vec<String> = ["Layout", "Close Mog", "Remodel"].map(String::from).into();
        let enabled: Vec<bool> = menu_rows(&open, None, true)
            .rows
            .iter()
            .map(|row| row.enabled)
            .collect();
        assert_eq!(enabled, [false, true, false]);
    }

    #[test]
    fn a_frame_longer_than_the_slots_is_clipped() {
        let choices = vec!["Storage".to_string(); MOG_MENU_ROWS + 2];
        assert_eq!(menu_rows(&choices, None, false).rows.len(), MOG_MENU_ROWS);
    }

    #[test]
    fn the_open_mog_row_has_the_long_help_title() {
        assert_eq!(
            row_help("Open Mog"),
            (
                "Open Mog House".into(),
                "Open your Mog House to party and alliance members.".into()
            )
        );
        assert_eq!(row_help("Unknown"), ("Unknown".into(), String::new()));
    }
}
