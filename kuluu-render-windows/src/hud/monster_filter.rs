//! The two filter windows of the monster Faculties list: the Type submenu and
//! the Refine by cost window. A feature fills [`MonsterFilterWindow`] and takes
//! the keys; each window is a shared menu list.
//!
//! Rows and order are in
//! docs/monstrosity-naming-and-faculties-filters-reference-implement-084c-w77-20261224.json.

use bevy::color::palettes::css;
use bevy::prelude::*;

use super::layout::{HudPlace, HudRegion};
use super::menu_list::{self, MenuList, MenuListRow, MenuListSet};
use super::style::{self, theme};

/// The Type submenu. Row `n` below [`TYPE_UNSORT_ROW`] is instinct family
/// `n + 1`.
pub const TYPE_ROWS: [&str; 20] = [
    "Aquans",
    "Amorphs",
    "Arcana",
    "Archaia",
    "Undead",
    "Vermin",
    "Vorageans",
    "Elementals",
    "Empty",
    "Demons",
    "Dragons",
    "Birds",
    "Beasts",
    "Plantoids",
    "Lizards",
    "Luminians",
    "Luminions",
    "Beastmen",
    "Other",
    "Unsort",
];
pub const TYPE_UNSORT_ROW: usize = TYPE_ROWS.len() - 1;
const COST_TITLE: &str = "Cost";
/// The buttons of the cost window, under the two fields.
const COST_BUTTONS: [&str; 3] = ["OK", "Cancel", "Unsort"];
/// A column heading row and the field row come before the buttons.
const COST_BUTTON_OFFSET: usize = 2;
const COST_SLOTS: usize = COST_BUTTON_OFFSET + COST_BUTTONS.len();
/// The reference turns the digits of a field orange while it takes steps.
const EDITING_TINT: Color = Color::Srgba(css::ORANGE);

/// The row of the cost window the cursor is on.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum CostRow {
    #[default]
    Fields,
    Ok,
    Cancel,
    Unsort,
}

impl CostRow {
    pub const ALL: [Self; 4] = [Self::Fields, Self::Ok, Self::Cancel, Self::Unsort];

    fn index(self) -> usize {
        Self::ALL.iter().position(|&row| row == self).unwrap_or(0)
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum CostColumn {
    #[default]
    Min,
    Max,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MonsterFilterView {
    Type {
        cursor: usize,
        /// One bit per family row, set when it can be chosen.
        enabled: u32,
    },
    Cost {
        min: u8,
        max: u8,
        row: CostRow,
        column: CostColumn,
        editing: bool,
    },
}

#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct MonsterFilterWindow(pub Option<MonsterFilterView>);

fn type_list(cursor: usize, enabled: u32) -> MenuList {
    MenuList {
        rows: TYPE_ROWS
            .iter()
            .enumerate()
            .map(|(row, label)| MenuListRow {
                enabled: row == TYPE_UNSORT_ROW || enabled & (1 << row) != 0,
                ..MenuListRow::pill(*label)
            })
            .collect(),
        cursor: Some(cursor),
        focused: true,
        ..default()
    }
}

fn cost_list(min: u8, max: u8, row: CostRow, column: CostColumn, editing: bool) -> MenuList {
    let tint = |field| {
        let focused = row == CostRow::Fields && column == field;
        match (focused, editing) {
            (true, true) => EDITING_TINT,
            (true, false) => theme::CURSOR,
            (false, _) => theme::LIST_TEXT,
        }
    };
    let heading = MenuListRow {
        note: Some("Max".into()),
        note_tint: Some(theme::LIST_TEXT),
        label_tint: Some(theme::LIST_TEXT),
        ..MenuListRow::new("Min  ~")
    };
    let fields = MenuListRow {
        note: Some(max.to_string()),
        note_tint: Some(tint(CostColumn::Max)),
        label_tint: Some(tint(CostColumn::Min)),
        ..MenuListRow::new(min.to_string())
    };
    let cursor = match row {
        CostRow::Fields => 1,
        button => COST_BUTTON_OFFSET + button.index() - 1,
    };
    MenuList {
        rows: [heading, fields]
            .into_iter()
            .chain(COST_BUTTONS.into_iter().map(MenuListRow::pill))
            .collect(),
        cursor: Some(cursor),
        focused: true,
        ..default()
    }
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
enum FilterList {
    Type,
    Cost,
}

pub struct MonsterFilterPresentationPlugin {
    spawn_schedule: bevy::ecs::schedule::InternedScheduleLabel,
}

impl MonsterFilterPresentationPlugin {
    /// `schedule` spawns the windows; the host despawns `InGameEntity` roots.
    pub fn new(schedule: impl bevy::ecs::schedule::ScheduleLabel) -> Self {
        Self {
            spawn_schedule: schedule.intern(),
        }
    }
}

impl Plugin for MonsterFilterPresentationPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<menu_list::MenuListPlugin>() {
            app.add_plugins(menu_list::MenuListPlugin);
        }
        app.init_resource::<MonsterFilterWindow>()
            .add_systems(self.spawn_schedule, spawn_filter_windows)
            .add_systems(Update, update_filter_windows.before(MenuListSet));
    }
}

fn spawn_filter_windows(mut commands: Commands) {
    for (which, title, slots) in [
        (FilterList::Type, None, TYPE_ROWS.len()),
        (FilterList::Cost, Some(COST_TITLE), COST_SLOTS),
    ] {
        let (list, mut node, fill, border) = menu_list::frame();
        if title.is_some() {
            node.margin = UiRect::top(style::space::TITLE_PROTRUSION.val());
        }
        commands
            .spawn((
                kuluu_render_core::components::InGameEntity,
                which,
                HudPlace::at(HudRegion::RightMenus),
                list,
                node,
                fill,
                border,
                GlobalZIndex(style::WINDOW_Z),
            ))
            .with_children(|list| {
                if let Some(title) = title {
                    crate::hud::chrome::spawn_title_row(list, |row| {
                        style::spawn_title(row, (), title);
                    });
                }
                menu_list::spawn_slots(list, slots, |_, _| {});
            });
    }
}

fn update_filter_windows(
    window: Res<MonsterFilterWindow>,
    mut lists: Query<(&FilterList, &mut Node, &mut MenuList)>,
) {
    for (which, mut node, mut list) in &mut lists {
        let want = match (which, window.0) {
            (FilterList::Type, Some(MonsterFilterView::Type { cursor, enabled })) => {
                Some(type_list(cursor, enabled))
            }
            (
                FilterList::Cost,
                Some(MonsterFilterView::Cost {
                    min,
                    max,
                    row,
                    column,
                    editing,
                }),
            ) => Some(cost_list(min, max, row, column, editing)),
            _ => None,
        };
        menu_list::present(&mut node, &mut list, want);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_type_list_greys_the_families_it_is_not_given() {
        let list = type_list(12, 1 << 12);
        let labels: Vec<_> = list.rows.iter().map(|row| row.label.as_str()).collect();
        assert_eq!(labels, TYPE_ROWS);
        let enabled: Vec<_> = list
            .rows
            .iter()
            .filter(|row| row.enabled)
            .map(|row| row.label.as_str())
            .collect();
        assert_eq!(enabled, ["Beasts", "Unsort"]);
        assert_eq!(list.cursor, Some(12));
    }

    #[test]
    fn the_cost_list_shows_both_fields_over_the_three_buttons() {
        let list = cost_list(5, 10, CostRow::Fields, CostColumn::Max, true);
        let labels: Vec<_> = list.rows.iter().map(|row| row.label.as_str()).collect();
        assert_eq!(labels, ["Min  ~", "5", "OK", "Cancel", "Unsort"]);
        assert_eq!(list.rows[1].note.as_deref(), Some("10"));
        assert_eq!(list.rows[1].note_tint, Some(EDITING_TINT));
        assert_eq!(list.rows[1].label_tint, Some(theme::LIST_TEXT));
        assert_eq!(list.cursor, Some(1));
        let cursor = |row| cost_list(1, 50, row, CostColumn::Min, false).cursor;
        assert_eq!(CostRow::ALL.map(cursor), [1, 2, 3, 4].map(Some));
    }
}
