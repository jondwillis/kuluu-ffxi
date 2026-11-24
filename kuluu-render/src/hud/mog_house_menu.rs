//! Baseline presentation of the Mog House root menu, from the pinned
//! reference at 1280x720 (kuluu-next-zdd.28), and of its Gardening and Layout
//! levels (docs/mog-house-services-observations.json).
//!
//! The reference draws every row at once in a Commands-width column at the
//! lower left, above the chat log, with no title. The help bar names the
//! focused row. The Layout menu takes the same place. The safe chooser opens
//! at the upper right; the Layout menu stays drawn behind it and the root
//! menu does not. Input stays with the dialog input owner; this module reads
//! the snapshot frame and the `InputMode::Dialog` cursor and writes the
//! shared menu lists only. Other submenus keep their generic owners.

use bevy::ecs::schedule::{InternedScheduleLabel, ScheduleLabel};
use bevy::prelude::*;

use crate::hud::dialog::{mog_house_menu_frame, DialogChoiceButton, MogHouseMenuOwned};
use crate::hud::layout::{HudPlace, HudRegion};
use crate::hud::menu_list::{self, MenuList, MenuListRow, MenuListSet};
use crate::hud::style;
use crate::hud_hide::HudHidden;
use crate::input_mode::InputMode;
use crate::snapshot::SceneState;
use kuluu_snapshot::MogHouseMenuLevel;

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

/// Rows of the Layout menu with their help lines. The help title is Layout
/// for each row.
const LAYOUT_ROWS: [(&str, &str); 3] = [
    ("Layout", "Place a piece of furniture in your Mog House."),
    (
        "Remove All",
        "Clear away all furnishings from this floor of your Mog House.",
    ),
    ("Back", "Quit rearranging the furniture."),
];

/// Help of the Layout view while no menu is drawn.
const LAYOUT_PLACE_HELP: &str = "Select furniture to place in your room.";

/// Help bar title and line of the safe chooser rows.
const SAFE_HELP: [(&str, &str, &str); 2] = [
    (
        "Mog Safe",
        "Mog Safe",
        "Select furnishing from your Mog Safe.",
    ),
    (
        "Mog Safe 2",
        "Safe 2",
        "Select furnishing from your Mog Safe 2.",
    ),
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

/// The safe chooser at the upper right.
#[derive(Component)]
pub struct MogSafeChooserWindow;

#[derive(Component)]
pub struct MogHouseMenuRow {
    pub slot: usize,
}

pub fn spawn_mog_house_menu(mut commands: Commands) {
    commands
        .spawn((
            crate::components::InGameEntity,
            MogHouseMenuWindow,
            // The reference draws no compass or clock while this menu shows.
            crate::hud::item_screen::CoversCompassClock,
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
    commands
        .spawn((
            crate::components::InGameEntity,
            MogSafeChooserWindow,
            HudPlace::at(HudRegion::RightMenus),
            menu_list::frame(),
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|window| {
            menu_list::spawn_slots(window, SAFE_HELP.len(), |row, slot| {
                row.insert(DialogChoiceButton {
                    choice: slot as u32,
                });
            });
        });
}

fn plain_rows<'a>(
    labels: impl Iterator<Item = &'a str>,
    cursor: Option<usize>,
    focused: bool,
) -> MenuList {
    MenuList {
        question: None,
        rows: labels.map(MenuListRow::new).collect(),
        cursor,
        focused,
    }
}

/// What the two windows and the help bar show for one frame.
#[derive(Default)]
struct Presentation {
    lower: Option<MenuList>,
    chooser: Option<MenuList>,
    help: Option<(String, String)>,
}

fn presentation(
    level: MogHouseMenuLevel,
    choices: &[String],
    cursor: Option<usize>,
    home_house: bool,
) -> Presentation {
    let label = cursor.and_then(|cursor| choices.get(cursor));
    let labels = || choices.iter().map(String::as_str);
    let safe_help = || {
        label.and_then(|label| {
            SAFE_HELP
                .iter()
                .find(|(row, _, _)| row == label)
                .map(|(_, title, line)| (title.to_string(), line.to_string()))
        })
    };
    let layout_rows = || LAYOUT_ROWS.iter().map(|(row, _)| *row);
    match level {
        MogHouseMenuLevel::Root => Presentation {
            lower: Some(menu_rows(choices, cursor, home_house)),
            chooser: None,
            help: label.map(|label| row_help(label)),
        },
        MogHouseMenuLevel::GardeningSafe => Presentation {
            lower: None,
            chooser: Some(plain_rows(labels(), cursor, cursor.is_some())),
            help: safe_help(),
        },
        MogHouseMenuLevel::Layout => Presentation {
            lower: Some(plain_rows(labels(), cursor, cursor.is_some())),
            chooser: None,
            help: label.and_then(|label| {
                LAYOUT_ROWS
                    .iter()
                    .find(|(row, _)| row == label)
                    .map(|(_, line)| ("Layout".to_string(), line.to_string()))
            }),
        },
        // The Layout menu stays behind the chooser with its first row marked.
        MogHouseMenuLevel::LayoutSafe => Presentation {
            lower: Some(plain_rows(layout_rows(), Some(0), false)),
            chooser: Some(plain_rows(labels(), cursor, cursor.is_some())),
            help: safe_help(),
        },
        MogHouseMenuLevel::LayoutPlace => Presentation {
            lower: None,
            chooser: None,
            help: Some(("Layout".to_string(), LAYOUT_PLACE_HELP.to_string())),
        },
    }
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
                // The reference draws the root rows as pill buttons.
                pill: true,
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
    mut windows: Query<
        (&mut Node, &mut MenuList),
        (With<MogHouseMenuWindow>, Without<MogSafeChooserWindow>),
    >,
    mut choosers: Query<(&mut Node, &mut MenuList), With<MogSafeChooserWindow>>,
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
    let Presentation {
        lower,
        chooser,
        help: want_help,
    } = frame
        .and_then(|dialog| Some((dialog.mog_house_menu_level()?, dialog)))
        .map(|(level, dialog)| {
            presentation(
                level,
                &dialog.choices,
                cursor,
                snap.mog_house_in_home_nation(),
            )
        })
        .unwrap_or_default();
    for (mut node, mut list) in &mut windows {
        menu_list::present(&mut node, &mut list, lower.clone());
    }
    for (mut node, mut list) in &mut choosers {
        menu_list::present(&mut node, &mut list, chooser.clone());
    }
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
        assert!(list.rows.iter().all(|row| row.pill));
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
    fn the_levels_use_the_windows_the_reference_used() {
        let labels =
            |rows: &[&str]| -> Vec<String> { rows.iter().map(|row| row.to_string()).collect() };
        let safes = labels(&["Mog Safe", "Mog Safe 2"]);

        let gardening = presentation(MogHouseMenuLevel::GardeningSafe, &safes, Some(1), true);
        assert!(gardening.lower.is_none());
        assert_eq!(gardening.chooser.unwrap().cursor, Some(1));
        assert_eq!(
            gardening.help,
            Some((
                "Safe 2".into(),
                "Select furnishing from your Mog Safe 2.".into()
            ))
        );

        let layout_rows = labels(&["Layout", "Remove All", "Back"]);
        let layout = presentation(MogHouseMenuLevel::Layout, &layout_rows, Some(2), true);
        assert!(layout.chooser.is_none());
        assert!(layout.lower.unwrap().focused);
        assert_eq!(
            layout.help,
            Some(("Layout".into(), "Quit rearranging the furniture.".into()))
        );

        let chooser = presentation(MogHouseMenuLevel::LayoutSafe, &safes, Some(0), true);
        let behind = chooser.lower.unwrap();
        assert_eq!(behind.rows.len(), 3);
        assert!(!behind.focused);
        assert!(chooser.chooser.unwrap().focused);

        let place = presentation(
            MogHouseMenuLevel::LayoutPlace,
            &labels(&[""]),
            Some(0),
            true,
        );
        assert!(place.lower.is_none() && place.chooser.is_none());
        assert_eq!(
            place.help,
            Some((
                "Layout".into(),
                "Select furniture to place in your room.".into()
            ))
        );
    }

    /// The compass and clock yield to the menu window, not the safe chooser.
    #[test]
    fn only_the_menu_window_covers_the_compass_and_clock() {
        use crate::hud::item_screen::CoversCompassClock;
        let mut app = App::new();
        app.add_systems(Update, spawn_mog_house_menu);
        app.update();
        let world = app.world_mut();
        let mut windows =
            world.query_filtered::<Has<CoversCompassClock>, With<MogHouseMenuWindow>>();
        assert!(windows.iter(world).all(|covers| covers));
        let mut choosers =
            world.query_filtered::<Has<CoversCompassClock>, With<MogSafeChooserWindow>>();
        assert!(choosers.iter(world).all(|covers| !covers));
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
