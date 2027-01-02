//! Baseline presentation of the Mog House root menu, from the pinned
//! reference at 1280x720 (kuluu-next-zdd.28), and of its Gardening and Layout
//! levels (docs/mog-house-services-observations.json).
//!
//! The reference draws every row at once in a Commands-width column at the
//! lower left, above the chat log, with no title. The help bar names the
//! focused row. The Layout menu takes the same place. The safe chooser opens
//! at the upper right; the menu that opened it in the Layout view stays drawn
//! behind it and the root menu does not. Input stays with the dialog input
//! owner; this module reads the snapshot frame and the `InputMode::Dialog`
//! cursor and writes the shared menu lists only. The plugin also adds the
//! Layout furnishing list ([`crate::hud::mog_layout_list`]) and the
//! mannequin's slot grid ([`crate::hud::mog_mannequin`]). Other submenus keep
//! their generic owners.

use bevy::ecs::schedule::{InternedScheduleLabel, ScheduleLabel};
use bevy::prelude::*;

use crate::hud::dialog::{mog_house_menu_frame, DialogChoiceButton, MogHouseMenuOwned};
use crate::hud::layout::{HudPlace, HudRegion};
use crate::hud::menu_list::{self, MenuList, MenuListRow, MenuListSet};
use crate::hud::style::{self, theme};
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_ui::hud_hide::HudHidden;
use kuluu_render_ui::input_mode::InputMode;
use kuluu_snapshot::{
    ChoiceColorRun, MogHouseMenuLevel, CHOICE_RUN_UNAVAILABLE, JOB_RUN_DIM, JOB_RUN_MAIN_LEVEL,
    JOB_RUN_SUB_LEVEL,
};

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

/// Help bar title and line of the Main Job and Support Job rows. The help
/// title of both rows is the row's own name.
const JOB_TYPE_HELP: [(&str, &str); 2] = [
    ("Main Job", "Set your main job."),
    ("Support Job", "Set your support job."),
];

/// Help of the job grid, which names the Change Jobs row for every cell.
const JOB_GRID_HELP: (&str, &str) = ("Change Jobs", "Select the job you want to change to.");

/// Help title of both rows of the Delivery Box chooser.
const DELIVERY_HELP_TITLE: &str = "Delivery Box";
/// Entries of the menu help table that describe the Receive and Send rows.
const DELIVERY_HELP_ENTRIES: [u16; 2] = [715, 716];

/// Level colours of the job grid: the main job's level is yellow, the support
/// job's level is blue, and every other level has the text colour.
const MAIN_LEVEL_TINT: Color = Color::srgb_u8(255, 214, 51);
const SUB_LEVEL_TINT: Color = Color::srgb_u8(84, 168, 255);

/// Help of the Layout view while no menu is drawn, and of the placement grid.
const LAYOUT_PLACE_HELP: &str = "Select furniture to place in your room.";

/// Help line of the furnishing list. Its title is the safe and its count.
const LAYOUT_LIST_HELP: &str = "Select an item.";

/// Help line of the Equip row and of the mannequin's slot grid
/// (docs/mog-house-mannequin-dress-paired-implement-1462-w84-20261223.json).
const MANNEQUIN_HELP: &str = "Change the equipment on your mannequin.";
/// Help line of one slot's item list.
const MANNEQUIN_PICK_HELP: &str = "Select an item.";

/// Rows of a placed furnishing's menu with their help lines
/// (docs/mog-layout-reference-observations-20261216.json). The help title is
/// Layout for each row.
const LAYOUT_ITEM_ROWS: [(&str, &str); 5] = [
    ("Equip", MANNEQUIN_HELP),
    ("Rearrange", "Move furniture."),
    ("Remove", "Clear away furniture."),
    LAYOUT_ROWS[0],
    LAYOUT_ROWS[1],
];

/// Pot menu rows with the menu help table entry of each help line, under the
/// title Gardening. Frames showed the Examine and Plant Seeds lines
/// (docs/mog-gardening-reference-observations-implement-ad37-w39-20261216.json).
/// The other entries sit beside them in the table and no frame showed them.
const POT_ROW_HELP: [(&str, u16); 6] = [
    ("Examine", 369),
    ("Plant Seeds", 370),
    ("Dry Flowers", 372),
    ("Empty Pot", 373),
    ("Feed Crystal", 375),
    ("Harvest", 376),
];
const POT_EXIT_HELP: &str = "Return.";
const POT_HELP_TITLE: &str = "Gardening";
/// The pot menus behind the seed chooser and the crystal chooser, and the row
/// that opened each.
const SOW_POT_ROWS: [&str; 3] = ["Examine", "Plant Seeds", "Exit"];
const FEED_POT_ROWS: [&str; 5] = [
    "Examine",
    "Feed Crystal",
    "Dry Flowers",
    "Empty Pot",
    "Exit",
];
const PLANT_SEEDS: usize = 1;
const FEED_CRYSTAL: usize = 1;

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

/// Rows the reference drew dim in a house outside the player's home nation
/// (docs/mog-house-row-availability-observations.json). Remodel is dim there
/// and wherever the frame marks it unavailable.
const AWAY_DIM_ROWS: [&str; 2] = ["Layout", "Open Mog"];

/// Help of the Remodel style list, and its rows for the question drawn over it
/// (docs/world-npc-mog-house-paired-observations-20261128.json).
const REMODEL_LIST_HELP: (&str, &str) = ("Remodel", "Select house style.");
const REMODEL_ROWS: [&str; 5] = [
    "No changes",
    "San d'Orian style",
    "Bastokan style",
    "Windurstian style",
    "Mog Patio",
];
const PATIO_ROW: usize = 4;

/// Help bar content for the focused Mog House menu row: title and line, then
/// the used and capacity count the bar stacks beside the title.
#[derive(Resource, Debug, Default, PartialEq)]
pub struct MogHouseMenuHelp(pub Option<(String, String)>, pub Option<(usize, usize)>);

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
        crate::hud::dialog::add_dialog_choice_pointer(app);
        if !app.is_plugin_added::<menu_list::MenuListPlugin>() {
            app.add_plugins(menu_list::MenuListPlugin);
        }
        // The Layout list's card draws element icons.
        crate::hud::tinted_text::add_tinted_text(app);
        crate::hud::item_screen::add_detail_icon_plates(app);
        app.init_resource::<MogHouseMenuOwned>()
            .init_resource::<MogHouseMenuHelp>()
            .init_resource::<crate::hud::item_dat_root::ItemDatRoot>()
            .init_resource::<crate::hud::item_dat_root::ItemIconCache>()
            .add_systems(
                self.spawn_schedule,
                (
                    spawn_mog_house_menu,
                    crate::hud::mog_layout_list::spawn_layout_list,
                    crate::hud::mog_mannequin::spawn_mannequin_window,
                ),
            )
            .add_systems(
                Update,
                (
                    update_mog_house_menu
                        .before(MenuListSet)
                        .before(crate::hud::menu_help_bar::update_menu_help_bar),
                    crate::hud::mog_layout_list::update_layout_list,
                    crate::hud::mog_mannequin::update_mannequin_window.before(MenuListSet),
                )
                    .in_set(MogHouseMenuPresentationSet),
            );
    }
}

#[derive(Component)]
pub struct MogHouseMenuWindow;

/// The safe chooser at the upper right.
#[derive(Component)]
pub struct MogSafeChooserWindow;

/// The job grid: a framed window that holds one list for each column.
#[derive(Component)]
pub struct JobGridWindow;

/// A column of the job grid. Cell `n` is in column `n % 2`, row `n / 2`.
#[derive(Component)]
pub struct JobGridColumn(pub usize);

/// Cells of the job grid in a row.
const JOB_GRID_COLUMNS: usize = 2;
/// Cells the job grid can draw: 22 jobs, 11 rows of two.
const JOB_GRID_SLOTS: usize = 11;

#[derive(Component)]
pub struct MogHouseMenuRow {
    pub slot: usize,
}

pub fn spawn_mog_house_menu(mut commands: Commands) {
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            MogHouseMenuWindow,
            // The reference draws no compass or clock while this menu shows.
            crate::hud::item_screen::CoversCompassClock,
            // The window stands on the chat log and follows its top edge.
            HudPlace::at(HudRegion::AboveChat).order(-1),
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
    let (frame, fill, border) = crate::hud::chrome::menu_frame();
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            JobGridWindow,
            // The grid takes the chooser's place, and the reference draws no
            // compass or clock behind it.
            crate::hud::item_screen::CoversCompassClock,
            HudPlace::at(HudRegion::AboveChat).order(-1),
            Node {
                display: Display::None,
                flex_direction: FlexDirection::Row,
                padding: UiRect::vertical(menu_list::FRAME_PADDING.val()),
                ..frame
            },
            fill,
            border,
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|window| {
            for column in 0..JOB_GRID_COLUMNS {
                window
                    .spawn((
                        JobGridColumn(column),
                        MenuList::default(),
                        Node {
                            flex_direction: FlexDirection::Column,
                            min_width: style::space::PANEL_WIDTH.val(),
                            ..default()
                        },
                    ))
                    .with_children(|list| {
                        menu_list::spawn_slots(list, JOB_GRID_SLOTS, |row, slot| {
                            row.insert(DialogChoiceButton {
                                choice: (slot * JOB_GRID_COLUMNS + column) as u32,
                            });
                        });
                    });
            }
        });
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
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

/// Rows drawn as pill buttons, as the reference drew the Gardening and Layout
/// rows.
fn pill_rows<'a>(
    labels: impl Iterator<Item = &'a str>,
    cursor: Option<usize>,
    focused: bool,
) -> MenuList {
    let mut list = plain_rows(labels, cursor, focused);
    for row in &mut list.rows {
        row.pill = true;
    }
    list
}

/// What the two windows and the help bar show for one frame.
#[derive(Default)]
struct Presentation {
    lower: Option<MenuList>,
    chooser: Option<MenuList>,
    /// The two columns of the job grid.
    grid: Option<[MenuList; JOB_GRID_COLUMNS]>,
    help: Option<(String, String)>,
    /// The shared Yes | No window draws over `lower`, so `lower` takes no
    /// place in the row and the question box stands in its own column.
    under_question: bool,
}

/// The width and right margin of the lower list's window. Under a question the
/// margin takes back the panel width and the row gap, so the window holds no
/// place in the row.
fn list_footprint(under_question: bool) -> (Val, Val) {
    if under_question {
        let width = style::space::PANEL_WIDTH;
        (width.val(), (-width.plus(style::space::GUTTER)).val())
    } else {
        (Val::Auto, Val::ZERO)
    }
}

/// What a frame at `level` draws. `list_title` is the help title of the
/// furnishing list.
fn presentation(
    level: MogHouseMenuLevel,
    choices: &[String],
    colors: &[Vec<ChoiceColorRun>],
    cursor: Option<usize>,
    home_house: bool,
    list_title: Option<String>,
    delivery_help: [&str; 2],
    pot_help: impl Fn(u16) -> Option<String>,
    patio_plan: bool,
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
    let layout_help = |rows: &[(&str, &str)]| {
        label.and_then(|label| {
            rows.iter()
                .find(|(row, _)| row == label)
                .map(|(_, line)| ("Layout".to_string(), line.to_string()))
        })
    };
    let place_help = || Some(("Layout".to_string(), LAYOUT_PLACE_HELP.to_string()));
    let sow_rows = || SOW_POT_ROWS.iter().copied();
    let feed_rows = || FEED_POT_ROWS.iter().copied();
    match level {
        MogHouseMenuLevel::Root => Presentation {
            lower: Some(menu_rows(choices, colors, cursor, home_house)),
            chooser: None,
            help: label.map(|label| row_help(label)),
            ..Presentation::default()
        },
        MogHouseMenuLevel::JobType => Presentation {
            lower: Some(job_type_rows(choices, colors, cursor)),
            help: cursor
                .and_then(|row| JOB_TYPE_HELP.get(row))
                .map(|(title, line)| (title.to_string(), line.to_string())),
            ..Presentation::default()
        },
        MogHouseMenuLevel::JobGrid => Presentation {
            grid: Some(job_grid_columns(choices, colors, cursor)),
            help: Some((JOB_GRID_HELP.0.to_string(), JOB_GRID_HELP.1.to_string())),
            ..Presentation::default()
        },
        MogHouseMenuLevel::DeliveryChooser => Presentation {
            lower: Some(pill_rows(labels(), cursor, cursor.is_some())),
            help: cursor
                .and_then(|row| delivery_help.get(row))
                .map(|line| (DELIVERY_HELP_TITLE.to_string(), line.to_string())),
            ..Presentation::default()
        },
        MogHouseMenuLevel::GardeningSafe => Presentation {
            lower: None,
            chooser: Some(pill_rows(labels(), cursor, cursor.is_some())),
            help: safe_help(),
            ..Presentation::default()
        },
        MogHouseMenuLevel::Layout => Presentation {
            lower: Some(layout_list(choices, colors, cursor)),
            chooser: None,
            help: layout_help(&LAYOUT_ROWS),
            ..Presentation::default()
        },
        MogHouseMenuLevel::LayoutItem => Presentation {
            lower: Some(layout_list(choices, colors, cursor)),
            help: layout_help(&LAYOUT_ITEM_ROWS),
            ..Presentation::default()
        },
        // The mannequin module draws the grid, the list and the card.
        MogHouseMenuLevel::MannequinEquip
        | MogHouseMenuLevel::MannequinPlace
        | MogHouseMenuLevel::MannequinUnequipAll => Presentation {
            help: Some(("Layout".to_string(), MANNEQUIN_HELP.to_string())),
            ..Presentation::default()
        },
        MogHouseMenuLevel::MannequinPick | MogHouseMenuLevel::MannequinList => Presentation {
            help: Some(("Layout".to_string(), MANNEQUIN_PICK_HELP.to_string())),
            ..Presentation::default()
        },
        // The list module draws the furnishing list and its card.
        MogHouseMenuLevel::LayoutList => Presentation {
            help: Some((list_title.unwrap_or_default(), LAYOUT_LIST_HELP.to_string())),
            ..Presentation::default()
        },
        // The grid draws no menu. The Remove All confirms are in the shared
        // Yes | No window over the no-menu view, whose help stays.
        MogHouseMenuLevel::LayoutPlacing
        | MogHouseMenuLevel::LayoutRemoveAll
        | MogHouseMenuLevel::LayoutDisposeGrowing => Presentation {
            help: place_help(),
            ..Presentation::default()
        },
        // [`keep_opening_menu`] replaces these rows with the menu that opened
        // the chooser.
        MogHouseMenuLevel::LayoutSafe => Presentation {
            lower: Some(pill_rows(layout_rows(), Some(0), false)),
            chooser: Some(pill_rows(labels(), cursor, cursor.is_some())),
            help: safe_help(),
            ..Presentation::default()
        },
        MogHouseMenuLevel::LayoutPlace => Presentation {
            lower: None,
            chooser: None,
            help: place_help(),
            ..Presentation::default()
        },
        // The list module draws the pots and the seeds and their card.
        MogHouseMenuLevel::GardeningPotList
        | MogHouseMenuLevel::GardeningSeedList
        | MogHouseMenuLevel::GardeningCrystalList => Presentation {
            help: Some((list_title.unwrap_or_default(), LAYOUT_LIST_HELP.to_string())),
            ..Presentation::default()
        },
        MogHouseMenuLevel::GardeningPot => Presentation {
            lower: Some(pill_rows(labels(), cursor, cursor.is_some())),
            help: label.map(|label| {
                let line = POT_ROW_HELP
                    .iter()
                    .find(|(row, _)| row == label)
                    .and_then(|&(_, entry)| pot_help(entry))
                    .or_else(|| (label == "Exit").then(|| POT_EXIT_HELP.to_string()));
                (POT_HELP_TITLE.to_string(), line.unwrap_or_default())
            }),
            ..Presentation::default()
        },
        // The pot menu stays behind the seed chooser and the Sow question
        // with Plant Seeds marked, and behind the crystal chooser and the
        // Feed question with Feed Crystal marked.
        MogHouseMenuLevel::GardeningSeedSafe => Presentation {
            lower: Some(pill_rows(sow_rows(), Some(PLANT_SEEDS), false)),
            chooser: Some(pill_rows(labels(), cursor, cursor.is_some())),
            help: safe_help(),
            ..Presentation::default()
        },
        // The question is in the shared Yes | No window, and the reference
        // draws no help bar. The other gardening questions were not captured
        // and keep the blank bar.
        MogHouseMenuLevel::GardeningSowConfirm => Presentation {
            lower: Some(pill_rows(sow_rows(), Some(PLANT_SEEDS), false)),
            under_question: true,
            ..Presentation::default()
        },
        MogHouseMenuLevel::GardeningCrystalSafe => Presentation {
            lower: Some(pill_rows(feed_rows(), Some(FEED_CRYSTAL), false)),
            chooser: Some(pill_rows(labels(), cursor, cursor.is_some())),
            help: safe_help(),
            ..Presentation::default()
        },
        MogHouseMenuLevel::GardeningFeedConfirm => Presentation {
            lower: Some(pill_rows(feed_rows(), Some(FEED_CRYSTAL), false)),
            help: Some((String::new(), String::new())),
            under_question: true,
            ..Presentation::default()
        },
        // The reference drew no pot menu behind the Empty, Dry and Harvest
        // questions.
        MogHouseMenuLevel::GardeningEmptyConfirm
        | MogHouseMenuLevel::GardeningDryConfirm
        | MogHouseMenuLevel::GardeningHarvestConfirm => Presentation {
            help: Some((String::new(), String::new())),
            ..Presentation::default()
        },
        MogHouseMenuLevel::RemodelStyles => Presentation {
            lower: Some(remodel_rows(labels(), cursor, |row| {
                has_run(colors, row, CHOICE_RUN_UNAVAILABLE)
            })),
            help: Some((
                REMODEL_LIST_HELP.0.to_string(),
                REMODEL_LIST_HELP.1.to_string(),
            )),
            ..Presentation::default()
        },
        // The style list stays behind the question, and the reference draws no
        // help bar.
        MogHouseMenuLevel::RemodelConfirm => Presentation {
            lower: Some(remodel_rows(REMODEL_ROWS.into_iter(), None, |row| {
                row == PATIO_ROW && !patio_plan
            })),
            under_question: true,
            ..Presentation::default()
        },
    }
}

/// The safe chooser opens over the Layout menu or a furnishing's menu, and the
/// reference keeps that menu drawn behind it with Layout marked. The chooser's frame carries only
/// its own rows, so `opening` holds the last of those menus.
fn keep_opening_menu(
    level: Option<MogHouseMenuLevel>,
    lower: &mut Option<MenuList>,
    opening: &mut Option<MenuList>,
) {
    match level {
        Some(MogHouseMenuLevel::Layout | MogHouseMenuLevel::LayoutItem) => {
            opening.clone_from(lower);
        }
        Some(MogHouseMenuLevel::LayoutSafe) => {
            if let Some(menu) = opening {
                *lower = Some(MenuList {
                    cursor: menu
                        .rows
                        .iter()
                        .position(|row| row.label == LAYOUT_ROWS[0].0),
                    focused: false,
                    ..menu.clone()
                });
            }
        }
        _ => {}
    }
}

/// The rows of a Layout menu, with a row the frame marks unavailable dim.
fn layout_list(
    choices: &[String],
    colors: &[Vec<ChoiceColorRun>],
    cursor: Option<usize>,
) -> MenuList {
    let mut list = pill_rows(choices.iter().map(String::as_str), cursor, cursor.is_some());
    for (row, entry) in list.rows.iter_mut().enumerate() {
        entry.enabled = !has_run(colors, row, kuluu_snapshot::CHOICE_RUN_UNAVAILABLE);
    }
    list
}

/// The Remodel style list, with the rows `locked` names dim.
fn remodel_rows<'a>(
    labels: impl Iterator<Item = &'a str>,
    cursor: Option<usize>,
    locked: impl Fn(usize) -> bool,
) -> MenuList {
    let mut list = plain_rows(labels, cursor, cursor.is_some());
    for (row, entry) in list.rows.iter_mut().enumerate() {
        entry.enabled = !locked(row);
    }
    list
}

/// Whether `row` of a frame has a run of colour `code`.
fn has_run(colors: &[Vec<ChoiceColorRun>], row: usize, code: u8) -> bool {
    colors
        .get(row)
        .is_some_and(|runs| runs.iter().any(|run| run.code == code))
}

/// The Main Job and Support Job rows, with a locked Support Job dim.
fn job_type_rows(
    choices: &[String],
    colors: &[Vec<ChoiceColorRun>],
    cursor: Option<usize>,
) -> MenuList {
    MenuList {
        question: None,
        rows: choices
            .iter()
            .enumerate()
            .map(|(row, label)| MenuListRow {
                enabled: !has_run(colors, row, JOB_RUN_DIM),
                pill: true,
                ..MenuListRow::new(label.as_str())
            })
            .collect(),
        cursor,
        focused: cursor.is_some(),
    }
}

/// The cells of the job grid dealt into its two columns. A cell reads its job
/// at the left and its level, in the colour of the job's role, at the right.
fn job_grid_columns(
    choices: &[String],
    colors: &[Vec<ChoiceColorRun>],
    cursor: Option<usize>,
) -> [MenuList; JOB_GRID_COLUMNS] {
    let mut columns: [MenuList; JOB_GRID_COLUMNS] = Default::default();
    for (cell, label) in choices
        .iter()
        .take(JOB_GRID_SLOTS * JOB_GRID_COLUMNS)
        .enumerate()
    {
        let (name, level) = label
            .rsplit_once(' ')
            .filter(|(_, level)| level.starts_with("L."))
            .unwrap_or((label.as_str(), ""));
        let tint = if has_run(colors, cell, JOB_RUN_MAIN_LEVEL) {
            MAIN_LEVEL_TINT
        } else if has_run(colors, cell, JOB_RUN_SUB_LEVEL) {
            SUB_LEVEL_TINT
        } else {
            theme::LIST_TEXT
        };
        columns[cell % JOB_GRID_COLUMNS].rows.push(MenuListRow {
            note: (!level.is_empty()).then(|| level.to_string()),
            note_tint: Some(tint),
            pill: true,
            ..MenuListRow::new(name)
        });
    }
    for (column, list) in columns.iter_mut().enumerate() {
        if let Some(cursor) = cursor.filter(|cursor| cursor % JOB_GRID_COLUMNS == column) {
            list.cursor = Some(cursor / JOB_GRID_COLUMNS);
            list.focused = true;
        }
    }
    columns
}

/// Names each unlocked cell from the install's job name table. The frame's
/// names come from the server's script enum, which misspells Puppetmaster.
fn name_jobs_from_install(
    columns: &mut [MenuList; JOB_GRID_COLUMNS],
    jobs: &ffxi_dat::MenuTextTable,
) {
    for (column, list) in columns.iter_mut().enumerate() {
        for (row, cell) in list.rows.iter_mut().enumerate() {
            let job = u16::try_from(row * JOB_GRID_COLUMNS + column + 1).ok();
            let name = job.and_then(|job| jobs.get(job));
            if let Some(name) = name.filter(|name| cell.note.is_some() && !name.is_empty()) {
                cell.label = name.to_string();
            }
        }
    }
}

/// The rows of the menu, with the rows the reference drew dim disabled.
fn menu_rows(
    choices: &[String],
    colors: &[Vec<ChoiceColorRun>],
    cursor: Option<usize>,
    home_house: bool,
) -> MenuList {
    // Layout is dim while the house is open, which the Close Mog label shows.
    let open = choices.iter().any(|label| label == "Close Mog");
    let dim: &[&str] = if home_house && !open {
        &[]
    } else {
        &AWAY_DIM_ROWS
    };
    MenuList {
        question: None,
        rows: choices
            .iter()
            .take(MOG_MENU_ROWS)
            .enumerate()
            .map(|(row, label)| MenuListRow {
                enabled: !dim.contains(&label.as_str())
                    && !has_run(colors, row, CHOICE_RUN_UNAVAILABLE),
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
    status_text: Option<Res<crate::hud::status_text::StatusText>>,
    mut help: ResMut<MogHouseMenuHelp>,
    mut opening: Local<Option<MenuList>>,
    mut windows: Query<
        (&mut Node, &mut MenuList),
        (With<MogHouseMenuWindow>, Without<MogSafeChooserWindow>),
    >,
    mut choosers: Query<(&mut Node, &mut MenuList), With<MogSafeChooserWindow>>,
    mut grids: Query<
        &mut Node,
        (
            With<JobGridWindow>,
            Without<MogHouseMenuWindow>,
            Without<MogSafeChooserWindow>,
            Without<JobGridColumn>,
        ),
    >,
    mut columns: Query<
        (&JobGridColumn, &mut Node, &mut MenuList),
        (
            Without<MogHouseMenuWindow>,
            Without<MogSafeChooserWindow>,
            Without<JobGridWindow>,
        ),
    >,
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
    let delivery_help = DELIVERY_HELP_ENTRIES.map(|entry| {
        status_text
            .as_ref()
            .and_then(|text| text.help.get(entry))
            .unwrap_or_default()
    });
    let Presentation {
        mut lower,
        chooser,
        mut grid,
        help: want_help,
        under_question,
    } = frame
        .and_then(|dialog| Some((dialog.mog_house_menu_level()?, dialog)))
        .map(|(level, dialog)| {
            presentation(
                level,
                &dialog.choices,
                &dialog.choice_colors,
                cursor,
                snap.mog_house_in_home_nation(),
                dialog
                    .layout_list_container()
                    .or_else(|| dialog.gardening_list().map(|list| list.container))
                    .map(|container| crate::hud::mog_layout_list::safe_name(container).to_string()),
                delivery_help,
                |entry| {
                    status_text
                        .as_ref()
                        .and_then(|text| text.help.get(entry))
                        .map(str::to_string)
                },
                dialog.nums.first() == Some(&1),
            )
        })
        .unwrap_or_default();
    if let (Some(columns), Some(text)) = (grid.as_mut(), status_text.as_deref()) {
        name_jobs_from_install(columns, &text.jobs);
    }
    keep_opening_menu(
        frame.and_then(|dialog| dialog.mog_house_menu_level()),
        &mut lower,
        &mut opening,
    );
    let (width, right) = list_footprint(under_question);
    for (mut node, mut list) in &mut windows {
        if (node.width, node.margin.right) != (width, right) {
            node.width = width;
            node.margin.right = right;
        }
        menu_list::present(&mut node, &mut list, lower.clone());
    }
    for (mut node, mut list) in &mut choosers {
        menu_list::present(&mut node, &mut list, chooser.clone());
    }
    for mut node in &mut grids {
        let display = if grid.is_some() {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
    }
    for (JobGridColumn(column), mut node, mut list) in &mut columns {
        let want = grid.as_ref().map(|columns| columns[*column].clone());
        menu_list::present(&mut node, &mut list, want);
    }
    // The Gardening lists name the safe with no count.
    let want_count = frame.and_then(|dialog| {
        let container = dialog.layout_list_container()?;
        let listed = dialog.item_rows.iter().flatten().count();
        crate::hud::mog_layout_list::list_counter(container, listed, snap)
    });
    help.set_if_neq(MogHouseMenuHelp(want_help, want_count));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cursor_row_has_focus_and_the_dim_rows_are_disabled() {
        let choices: Vec<String> = ["Storage", "Layout"].map(String::from).into();
        let list = menu_rows(&choices, &[], Some(1), false);
        assert_eq!(list.cursor, Some(1));
        assert!(list.focused);
        assert!(list.rows[0].enabled);
        assert!(list.rows.iter().all(|row| row.pill));
        assert!(!list.rows[1].enabled);
        assert!(!menu_rows(&choices, &[], None, false).focused);
        assert!(menu_rows(&choices, &[], Some(1), true).rows[1].enabled);
        let open: Vec<String> = ["Layout", "Close Mog", "Remodel"].map(String::from).into();
        let enabled: Vec<bool> = menu_rows(&open, &[], None, true)
            .rows
            .iter()
            .map(|row| row.enabled)
            .collect();
        assert_eq!(enabled, [false, true, true]);
    }

    #[test]
    fn the_remodel_question_has_no_help_bar() {
        let question = presentation(
            MogHouseMenuLevel::RemodelConfirm,
            &["Yes".to_string(), "No".to_string()],
            &[],
            Some(1),
            true,
            None,
            ["", ""],
            |_| None,
            false,
        );
        assert!(question.help.is_none());
        assert!(question.lower.is_some(), "the style list stays");
        assert!(question.under_question, "the question box covers the list");
    }

    #[test]
    fn only_the_list_under_a_question_leaves_the_row() {
        use MogHouseMenuLevel::{
            GardeningFeedConfirm, GardeningPot, GardeningSowConfirm, RemodelConfirm, RemodelStyles,
        };
        let under = |level| {
            presentation(level, &[], &[], None, true, None, ["", ""], |_| None, false)
                .under_question
        };
        for level in [RemodelConfirm, GardeningSowConfirm, GardeningFeedConfirm] {
            assert!(under(level), "{level:?}");
        }
        for level in [RemodelStyles, GardeningPot] {
            assert!(!under(level), "{level:?}");
        }

        let (width, right) = list_footprint(true);
        let (Val::Rem(width), Val::Rem(right)) = (width, right) else {
            panic!("a fixed width and margin");
        };
        assert!((width + right + style::space::GUTTER.rem()).abs() < 1e-5);
    }

    #[test]
    fn the_levels_use_the_windows_the_reference_used() {
        let labels =
            |rows: &[&str]| -> Vec<String> { rows.iter().map(|row| row.to_string()).collect() };
        let safes = labels(&["Mog Safe", "Mog Safe 2"]);

        let gardening = presentation(
            MogHouseMenuLevel::GardeningSafe,
            &safes,
            &[],
            Some(1),
            true,
            None,
            ["", ""],
            |_| None,
            false,
        );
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
        let layout = presentation(
            MogHouseMenuLevel::Layout,
            &layout_rows,
            &[],
            Some(2),
            true,
            None,
            ["", ""],
            |_| None,
            false,
        );
        assert!(layout.chooser.is_none());
        assert!(layout.lower.unwrap().focused);
        assert_eq!(
            layout.help,
            Some(("Layout".into(), "Quit rearranging the furniture.".into()))
        );

        let chooser = presentation(
            MogHouseMenuLevel::LayoutSafe,
            &safes,
            &[],
            Some(0),
            true,
            None,
            ["", ""],
            |_| None,
            false,
        );
        let behind = chooser.lower.unwrap();
        assert_eq!(behind.rows.len(), 3);
        assert!(!behind.focused);
        assert!(chooser.chooser.unwrap().focused);

        let place = presentation(
            MogHouseMenuLevel::LayoutPlace,
            &labels(&[""]),
            &[],
            Some(0),
            true,
            None,
            ["", ""],
            |_| None,
            false,
        );
        assert!(place.lower.is_none() && place.chooser.is_none());
        assert_eq!(
            place.help,
            Some((
                "Layout".into(),
                "Select furniture to place in your room.".into()
            ))
        );

        let list = presentation(
            MogHouseMenuLevel::LayoutList,
            &labels(&["Simple Bed", "Maple Table"]),
            &[],
            Some(0),
            true,
            Some("Mog Safe".into()),
            ["", ""],
            |_| None,
            false,
        );
        assert!(list.lower.is_none() && list.chooser.is_none());
        assert_eq!(
            list.help,
            Some(("Mog Safe".into(), "Select an item.".into()))
        );

        for level in [
            MogHouseMenuLevel::LayoutPlacing,
            MogHouseMenuLevel::LayoutRemoveAll,
            MogHouseMenuLevel::LayoutDisposeGrowing,
        ] {
            let grid = presentation(level, &[], &[], None, true, None, ["", ""], |_| None, false);
            assert!(grid.lower.is_none() && grid.chooser.is_none());
            assert_eq!(grid.help, place.help);
        }

        let item_rows = labels(&["Rearrange", "Remove", "Layout", "Remove All"]);
        let item = presentation(
            MogHouseMenuLevel::LayoutItem,
            &item_rows,
            &[],
            Some(1),
            true,
            None,
            ["", ""],
            |_| None,
            false,
        );
        assert_eq!(item.lower.unwrap().rows.len(), 4);
        assert_eq!(
            item.help,
            Some(("Layout".into(), "Clear away furniture.".into()))
        );
    }

    /// Frames 06, 07, 09, 10, 11 and 22 of
    /// docs/mog-gardening-reference-observations-implement-ad37-w39-20261216.json.
    #[test]
    fn the_gardening_levels_use_the_windows_the_reference_used() {
        let labels =
            |rows: &[&str]| -> Vec<String> { rows.iter().map(|row| row.to_string()).collect() };
        let at = |level, rows: &[String], cursor, title: Option<&str>| {
            presentation(
                level,
                rows,
                &[],
                cursor,
                true,
                title.map(String::from),
                ["", ""],
                |entry| (entry == 370).then(|| "Sow seeds into this flowerpot.".to_string()),
                false,
            )
        };
        let pots = labels(&["Brass Flowerpot"]);
        let list = at(
            MogHouseMenuLevel::GardeningPotList,
            &pots,
            Some(0),
            Some("Mog Safe"),
        );
        assert!(list.lower.is_none() && list.chooser.is_none());
        assert_eq!(
            list.help,
            Some(("Mog Safe".into(), "Select an item.".into()))
        );

        let pot_rows = labels(&["Examine", "Plant Seeds", "Exit"]);
        let pot = at(MogHouseMenuLevel::GardeningPot, &pot_rows, Some(1), None);
        let menu = pot.lower.unwrap();
        assert!(menu.focused && pot.chooser.is_none());
        assert_eq!(menu.cursor, Some(1));
        assert!(menu.rows.iter().all(|row| row.pill), "pill buttons");
        assert_eq!(
            pot.help,
            Some(("Gardening".into(), "Sow seeds into this flowerpot.".into()))
        );
        let sown = labels(&["Examine", "Empty Pot", "Exit"]);
        let help = at(MogHouseMenuLevel::GardeningPot, &sown, Some(2), None).help;
        assert_eq!(help, Some(("Gardening".into(), "Return.".into())));

        let safes = labels(&["Mog Safe", "Mog Safe 2"]);
        let chooser = at(MogHouseMenuLevel::GardeningSeedSafe, &safes, Some(0), None);
        let behind = chooser.lower.unwrap();
        assert!(!behind.focused);
        assert_eq!(behind.cursor, Some(1), "Plant Seeds stays marked");
        assert!(chooser.chooser.unwrap().focused);

        let seeds = at(
            MogHouseMenuLevel::GardeningSeedList,
            &labels(&["Herb Seeds"]),
            Some(0),
            Some("Mog Safe"),
        );
        assert!(seeds.lower.is_none() && seeds.chooser.is_none());

        let blank = Some((String::new(), String::new()));
        let yes_no = labels(&["Yes", "No"]);
        let sow = at(
            MogHouseMenuLevel::GardeningSowConfirm,
            &yes_no,
            Some(1),
            None,
        );
        assert_eq!(sow.lower.unwrap().cursor, Some(1));
        assert!(
            sow.help.is_none(),
            "the Sow seeds? question draws no help bar"
        );
        let empty = at(
            MogHouseMenuLevel::GardeningEmptyConfirm,
            &yes_no,
            Some(1),
            None,
        );
        assert!(empty.lower.is_none() && empty.chooser.is_none());
        assert_eq!(empty.help, blank);

        let crystals = at(
            MogHouseMenuLevel::GardeningCrystalSafe,
            &safes,
            Some(0),
            None,
        );
        let behind = crystals.lower.unwrap();
        assert_eq!(behind.rows.len(), 5);
        assert_eq!(behind.cursor, Some(1), "Feed Crystal stays marked");
        let feed = at(
            MogHouseMenuLevel::GardeningFeedConfirm,
            &yes_no,
            Some(1),
            None,
        );
        assert!(feed.lower.is_some());
        for level in [
            MogHouseMenuLevel::GardeningDryConfirm,
            MogHouseMenuLevel::GardeningHarvestConfirm,
        ] {
            let asked = at(level, &yes_no, Some(1), None);
            assert!(asked.lower.is_none() && asked.chooser.is_none());
        }
    }

    /// The count goes to the help bar's stacked counter, so the title stays
    /// the safe's name. With the count inside the title, the name box was too
    /// narrow and the title scrolled.
    #[test]
    fn the_layout_list_titles_the_bar_with_the_name_and_a_separate_count() {
        use kuluu_render_ui::input_mode::DialogCursor;
        use kuluu_snapshot::{ContainerView, DialogState, SceneSnapshot, MOG_MENU_NPC_ID};
        let level = MogHouseMenuLevel::LayoutList;
        let snapshot = SceneSnapshot {
            dialog: Some(DialogState {
                npc_id: MOG_MENU_NPC_ID,
                prompt: Some(level.prompt().into()),
                nums: vec![1, 1, 2],
                item_rows: vec![Some(2), Some(23)],
                ..Default::default()
            }),
            containers: vec![ContainerView {
                id: 1,
                capacity: 50,
                items: Vec::new(),
            }],
            ..SceneSnapshot::default()
        };
        let mut app = App::new();
        app.insert_resource(SceneState {
            snapshot,
            ..Default::default()
        })
        .insert_resource(InputMode::Dialog(DialogCursor::default()))
        .insert_resource(MogHouseMenuOwned)
        .init_resource::<MogHouseMenuHelp>()
        .add_systems(Update, update_mog_house_menu);
        app.update();
        assert_eq!(
            *app.world().resource::<MogHouseMenuHelp>(),
            MogHouseMenuHelp(
                Some(("Mog Safe".into(), "Select an item.".into())),
                Some((2, 50)),
            )
        );
    }

    #[test]
    fn the_job_grid_takes_unlocked_names_from_the_install() {
        let cells: Vec<String> = ["Warrior L.75", "???"].map(String::from).into();
        let mut columns = job_grid_columns(&cells, &[], None);
        let jobs = crate::hud::status_text::test_table(&[(1, "Fighter"), (2, "Boxer")]);
        name_jobs_from_install(&mut columns, &jobs);
        assert_eq!(columns[0].rows[0].label, "Fighter");
        assert_eq!(columns[1].rows[0].label, "???");
    }

    #[test]
    fn the_delivery_chooser_draws_two_pill_rows_with_a_line_each() {
        let rows: Vec<String> = ["Receive", "Send"].map(String::from).into();
        let lines = ["first line", "second line"];
        for (cursor, line) in lines.into_iter().enumerate() {
            let shown = presentation(
                MogHouseMenuLevel::DeliveryChooser,
                &rows,
                &[],
                Some(cursor),
                true,
                None,
                lines,
                |_| None,
                false,
            );
            let list = shown.lower.expect("the chooser draws in the menu window");
            assert_eq!(list.rows.len(), 2);
            assert!(list.rows.iter().all(|row| row.pill));
            assert_eq!(shown.help, Some(("Delivery Box".into(), line.into())));
        }
    }

    #[test]
    fn the_job_chooser_dims_a_locked_support_row_and_helps_each_row() {
        let rows: Vec<String> = ["Main Job", "Support Job"].map(String::from).into();
        let dim = vec![
            Vec::new(),
            vec![ChoiceColorRun {
                start: 0,
                end: 11,
                code: JOB_RUN_DIM,
            }],
        ];
        let locked = presentation(
            MogHouseMenuLevel::JobType,
            &rows,
            &dim,
            Some(1),
            true,
            None,
            ["", ""],
            |_| None,
            false,
        );
        let list = locked.lower.expect("the chooser draws in the menu window");
        assert!(list.rows[0].enabled && !list.rows[1].enabled);
        assert_eq!(
            locked.help,
            Some(("Support Job".into(), "Set your support job.".into()))
        );
        let open = presentation(
            MogHouseMenuLevel::JobType,
            &rows,
            &[],
            Some(0),
            true,
            None,
            ["", ""],
            |_| None,
            false,
        );
        assert!(open.lower.unwrap().rows.iter().all(|row| row.enabled));
        assert_eq!(
            open.help,
            Some(("Main Job".into(), "Set your main job.".into()))
        );
    }

    #[test]
    fn the_job_grid_deals_cells_into_two_columns_with_tinted_levels() {
        let cells: Vec<String> = ["Warrior L.75", "???", "White Mage L.37", "Black Mage L.7"]
            .map(String::from)
            .into();
        let run = |code, start, end| vec![ChoiceColorRun { start, end, code }];
        let colors = vec![
            run(JOB_RUN_MAIN_LEVEL, 8, 12),
            Vec::new(),
            run(JOB_RUN_SUB_LEVEL, 11, 15),
            Vec::new(),
        ];
        let grid = presentation(
            MogHouseMenuLevel::JobGrid,
            &cells,
            &colors,
            Some(2),
            true,
            None,
            ["", ""],
            |_| None,
            false,
        );
        assert!(grid.lower.is_none() && grid.chooser.is_none());
        let [left, right] = grid.grid.expect("the grid window");
        assert_eq!(left.rows.len(), 2);
        assert_eq!(left.rows[0].label, "Warrior");
        assert_eq!(left.rows[0].note.as_deref(), Some("L.75"));
        assert_eq!(left.rows[0].note_tint, Some(MAIN_LEVEL_TINT));
        assert_eq!(left.rows[1].note_tint, Some(SUB_LEVEL_TINT));
        assert_eq!(right.rows[1].note_tint, Some(theme::LIST_TEXT));
        assert_eq!(right.rows[0].label, "???");
        assert_eq!(right.rows[0].note, None);
        assert_eq!((left.cursor, right.cursor), (Some(1), None));
        assert_eq!(
            grid.help,
            Some((
                "Change Jobs".into(),
                "Select the job you want to change to.".into()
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

    /// The reference draws the chooser, Layout and Remove All rows as pills.
    #[test]
    fn the_layout_menus_and_their_safe_chooser_draw_pill_rows() {
        let labels =
            |rows: &[&str]| -> Vec<String> { rows.iter().map(|row| row.to_string()).collect() };
        for (level, rows) in [
            (
                MogHouseMenuLevel::Layout,
                labels(&["Layout", "Remove All", "Back"]),
            ),
            (
                MogHouseMenuLevel::LayoutItem,
                labels(&["Rearrange", "Remove", "Layout", "Remove All"]),
            ),
            (
                MogHouseMenuLevel::LayoutSafe,
                labels(&["Mog Safe", "Mog Safe 2"]),
            ),
        ] {
            let shown = presentation(
                level,
                &rows,
                &[],
                Some(1),
                true,
                None,
                ["", ""],
                |_| None,
                false,
            );
            for list in [shown.lower, shown.chooser].into_iter().flatten() {
                assert!(list.rows.iter().all(|row| row.pill), "{level:?}");
            }
        }
    }

    /// As in the reference, a furnishing's
    /// menu stays behind the chooser it opened, with Layout marked.
    #[test]
    fn the_menu_that_opened_the_safe_chooser_stays_behind_it() {
        use kuluu_render_ui::input_mode::DialogCursor;
        use kuluu_snapshot::{DialogState, MOG_MENU_NPC_ID};
        let mut app = App::new();
        app.insert_resource(SceneState::default())
            .insert_resource(InputMode::Dialog(DialogCursor::default()))
            .insert_resource(MogHouseMenuOwned)
            .init_resource::<MogHouseMenuHelp>()
            .add_systems(Startup, spawn_mog_house_menu)
            .add_systems(Update, update_mog_house_menu);
        let mut lower = |level: MogHouseMenuLevel, rows: &[&str]| {
            app.world_mut().resource_mut::<SceneState>().snapshot.dialog = Some(DialogState {
                npc_id: MOG_MENU_NPC_ID,
                prompt: Some(level.prompt().into()),
                choices: rows.iter().map(|row| row.to_string()).collect(),
                ..Default::default()
            });
            app.update();
            let world = app.world_mut();
            world
                .query_filtered::<&MenuList, With<MogHouseMenuWindow>>()
                .single(world)
                .unwrap()
                .clone()
        };
        let safes = ["Mog Safe", "Mog Safe 2"];
        for (level, rows, layout_row) in [
            (
                MogHouseMenuLevel::LayoutItem,
                &["Rearrange", "Remove", "Layout", "Remove All"][..],
                2,
            ),
            (
                MogHouseMenuLevel::Layout,
                &["Layout", "Remove All", "Back"][..],
                0,
            ),
        ] {
            lower(level, rows);
            let behind = lower(MogHouseMenuLevel::LayoutSafe, &safes);
            let drawn: Vec<&str> = behind.rows.iter().map(|row| row.label.as_str()).collect();
            assert_eq!(drawn, rows);
            assert_eq!(behind.cursor, Some(layout_row));
            assert!(!behind.focused);
        }
    }

    #[test]
    fn a_frame_longer_than_the_slots_is_clipped() {
        let choices = vec!["Storage".to_string(); MOG_MENU_ROWS + 2];
        assert_eq!(
            menu_rows(&choices, &[], None, false).rows.len(),
            MOG_MENU_ROWS
        );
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
