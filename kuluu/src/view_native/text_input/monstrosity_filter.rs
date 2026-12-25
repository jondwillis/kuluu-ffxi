//! The state of the two Faculties filters: the instinct family and the cost
//! range, their two windows and how long each choice lasts. Only the list is
//! narrowed; nothing is sent. Observed in
//! docs/monstrosity-naming-and-faculties-filters-reference-implement-084c-w77-20261224.json.
//! [`super::monstrosity_edit::MonstrosityEditPlugin`] owns it.

use bevy::prelude::*;
use ffxi_dat::instinct::Instinct;
use ffxi_dat::monipulator::instinct_family;
use kuluu_render::hud::menu_navigation::MenuRoute;
use kuluu_render::hud::monster_filter::{
    CostColumn, CostRow, MonsterFilterView, MonsterFilterWindow, TYPE_ROWS, TYPE_UNSORT_ROW,
};
use kuluu_render::{InputMode, MenuKind, MenuStack, SceneState};

use super::monstrosity_menu::FACULTIES_PAGE;

pub const COST_LOW: u8 = 1;
pub const COST_HIGH: u8 = 50;
/// What Left adds and Right takes from a cost field.
const COST_JUMP: u8 = 10;

/// The inclusive cost range. An instinct above [`COST_HIGH`] is never listed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CostRange {
    pub min: u8,
    pub max: u8,
}

impl Default for CostRange {
    fn default() -> Self {
        Self {
            min: COST_LOW,
            max: COST_HIGH,
        }
    }
}

impl CostRange {
    pub fn is_set(self) -> bool {
        self != Self::default()
    }

    fn contains(self, cost: u16) -> bool {
        (u16::from(self.min)..=u16::from(self.max)).contains(&cost)
    }

    /// Changes one end by `step`, inside the limits. An end that passes the
    /// other takes it along.
    fn step(&mut self, column: CostColumn, step: i16) {
        let limit = |value: u8| {
            (i16::from(value) + step).clamp(i16::from(COST_LOW), i16::from(COST_HIGH)) as u8
        };
        match column {
            CostColumn::Min => {
                self.min = limit(self.min);
                self.max = self.max.max(self.min);
            }
            CostColumn::Max => {
                self.max = limit(self.max);
                self.min = self.min.min(self.max);
            }
        }
    }
}

/// One key on an open filter window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilterKey {
    Up,
    Down,
    Left,
    Right,
    Confirm,
    Cancel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OpenWindow {
    Type {
        enabled: u32,
    },
    Cost {
        column: CostColumn,
        editing: bool,
        /// The range Cancel puts back.
        before: CostRange,
    },
}

#[derive(Resource, Debug, Default, Clone, PartialEq, Eq)]
pub struct InstinctFilter {
    /// The chosen family, `1..=19`.
    pub family: Option<u8>,
    pub cost: CostRange,
    window: Option<OpenWindow>,
    type_row: usize,
    cost_row: CostRow,
}

impl InstinctFilter {
    pub fn is_open(&self) -> bool {
        self.window.is_some()
    }

    pub fn matches(&self, instinct: &Instinct, families: &[u8]) -> bool {
        self.cost.contains(instinct.cost)
            && self
                .family
                .is_none_or(|family| instinct_family(families, instinct.value) == Some(family))
    }

    /// Opens the Type submenu. A family can be chosen when an instinct record
    /// belongs to it, whether or not the character owns that instinct.
    pub fn open_type(&mut self, records: &[Instinct], families: &[u8]) {
        let enabled = records
            .iter()
            .filter_map(|instinct| instinct_family(families, instinct.value))
            .fold(0u32, |mask, family| mask | 1 << (family - 1));
        self.window = Some(OpenWindow::Type { enabled });
    }

    pub fn open_cost(&mut self) {
        self.window = Some(OpenWindow::Cost {
            column: CostColumn::Min,
            editing: false,
            before: self.cost,
        });
    }

    pub fn key(&mut self, key: FilterKey) {
        match self.window {
            Some(OpenWindow::Type { enabled }) => self.type_key(key, enabled),
            Some(OpenWindow::Cost {
                column,
                editing,
                before,
            }) => self.cost_key(key, column, editing, before),
            None => {}
        }
    }

    fn type_key(&mut self, key: FilterKey, enabled: u32) {
        let count = TYPE_ROWS.len();
        match key {
            FilterKey::Up => self.type_row = (self.type_row + count - 1) % count,
            FilterKey::Down => self.type_row = (self.type_row + 1) % count,
            FilterKey::Confirm if self.type_row == TYPE_UNSORT_ROW => {
                self.family = None;
                self.window = None;
            }
            FilterKey::Confirm if enabled & (1 << self.type_row) != 0 => {
                self.family = Some(self.type_row as u8 + 1);
                self.window = None;
            }
            FilterKey::Cancel => self.window = None,
            FilterKey::Left | FilterKey::Right | FilterKey::Confirm => {}
        }
    }

    fn cost_key(&mut self, key: FilterKey, column: CostColumn, editing: bool, before: CostRange) {
        let window = |column, editing| {
            Some(OpenWindow::Cost {
                column,
                editing,
                before,
            })
        };
        if editing {
            let step = match key {
                FilterKey::Up => 1,
                FilterKey::Down => -1,
                FilterKey::Left => i16::from(COST_JUMP),
                FilterKey::Right => -i16::from(COST_JUMP),
                FilterKey::Confirm | FilterKey::Cancel => {
                    self.window = window(column, false);
                    return;
                }
            };
            self.cost.step(column, step);
            return;
        }
        let rows = CostRow::ALL;
        let at = rows
            .iter()
            .position(|&row| row == self.cost_row)
            .unwrap_or(0);
        match key {
            FilterKey::Up => self.cost_row = rows[(at + rows.len() - 1) % rows.len()],
            FilterKey::Down => self.cost_row = rows[(at + 1) % rows.len()],
            FilterKey::Left if self.cost_row == CostRow::Fields => {
                self.window = window(CostColumn::Min, false);
            }
            FilterKey::Right if self.cost_row == CostRow::Fields => {
                self.window = window(CostColumn::Max, false);
            }
            FilterKey::Left | FilterKey::Right => {}
            FilterKey::Confirm => match self.cost_row {
                CostRow::Fields => self.window = window(column, true),
                CostRow::Ok => self.window = None,
                CostRow::Cancel => {
                    self.cost = before;
                    self.window = None;
                }
                CostRow::Unsort => {
                    self.cost = CostRange::default();
                    self.window = None;
                }
            },
            FilterKey::Cancel => {
                self.cost = before;
                self.window = None;
            }
        }
    }

    pub fn view(&self) -> Option<MonsterFilterView> {
        Some(match self.window? {
            OpenWindow::Type { enabled } => MonsterFilterView::Type {
                cursor: self.type_row,
                enabled,
            },
            OpenWindow::Cost {
                column, editing, ..
            } => MonsterFilterView::Cost {
                min: self.cost.min,
                max: self.cost.max,
                row: self.cost_row,
                column,
                editing,
            },
        })
    }

    /// Applies how long each choice lasts to the menu stack: a window needs the
    /// Faculties list on top, the family lasts while Faculties is open, and the
    /// cost range and both cursors while any menu is.
    fn follow(&mut self, stack: Option<&MenuStack>) {
        let Some(stack) = stack else {
            *self = Self::default();
            return;
        };
        if !on_top(stack) {
            self.window = None;
        }
        if !stack.levels.iter().any(|level| level.kind == FACULTIES) {
            self.family = None;
        }
    }
}

const FACULTIES: MenuKind = MenuKind::Provided {
    route: MenuRoute::Customization,
    page: FACULTIES_PAGE,
};

fn on_top(stack: &MenuStack) -> bool {
    stack.current().is_some_and(|level| level.kind == FACULTIES)
}

/// Whether an open window takes the keys of `stack`.
pub fn takes_keys(filter: &InstinctFilter, stack: &MenuStack) -> bool {
    filter.is_open() && on_top(stack)
}

pub(super) fn follow_menus(
    mode: Option<Res<InputMode>>,
    scene: Option<Res<SceneState>>,
    mut filter: ResMut<InstinctFilter>,
    window: Option<ResMut<MonsterFilterWindow>>,
    mut zone_generation: Local<u64>,
) {
    let generation = scene
        .as_deref()
        .map_or(0, |scene| scene.snapshot.zone_generation);
    let stack = mode
        .as_deref()
        .and_then(|mode| match mode.menu_presentation() {
            InputMode::Menu(stack) => Some(stack),
            _ => None,
        });
    let mut next = filter.clone();
    if *zone_generation != generation {
        *zone_generation = generation;
        next = InstinctFilter::default();
    }
    next.follow(stack);
    filter.set_if_neq(next);
    if let Some(mut window) = window {
        window.set_if_neq(MonsterFilterWindow(filter.view()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn instinct(value: u16, cost: u16) -> Instinct {
        Instinct {
            value,
            name: value.to_string(),
            log_name: String::new(),
            description: String::new(),
            cost,
        }
    }

    /// Species 1 is a beast and species 2 an aquan.
    fn families() -> Vec<u8> {
        vec![0, 13, 1]
    }

    fn keys(filter: &mut InstinctFilter, keys: &[FilterKey]) {
        for &key in keys {
            filter.key(key);
        }
    }

    fn listed(filter: &InstinctFilter) -> Vec<u16> {
        [
            instinct(3, 2),
            instinct(4, 6),
            instinct(6, 4),
            instinct(7, 30),
            instinct(0x300, 10),
            instinct(9, 255),
        ]
        .iter()
        .filter(|record| filter.matches(record, &families()))
        .map(|record| record.value)
        .collect()
    }

    #[test]
    fn a_type_row_narrows_the_list_and_unsort_restores_it() {
        let mut filter = InstinctFilter::default();
        let all = listed(&filter);
        assert_eq!(all, [3, 4, 6, 7, 0x300]);
        let records = [instinct(3, 2), instinct(6, 4), instinct(0x300, 10)];
        filter.open_type(&records, &families());
        assert_eq!(
            filter.view(),
            Some(MonsterFilterView::Type {
                cursor: 0,
                enabled: 1 | 1 << 12 | 1 << 18,
            })
        );
        keys(&mut filter, &[FilterKey::Confirm]);
        assert_eq!((filter.family, filter.is_open()), (Some(1), false));
        assert_eq!(listed(&filter), [6, 7]);
        filter.open_type(&records, &families());
        keys(
            &mut filter,
            &[FilterKey::Down, FilterKey::Down, FilterKey::Confirm],
        );
        assert!(filter.is_open(), "a greyed family is inert");
        assert_eq!(filter.family, Some(1));
        keys(&mut filter, &[FilterKey::Up; 3]);
        assert!(
            matches!(
                filter.view(),
                Some(MonsterFilterView::Type {
                    cursor: TYPE_UNSORT_ROW,
                    ..
                })
            ),
            "the list wraps"
        );
        keys(&mut filter, &[FilterKey::Confirm]);
        assert_eq!(filter.family, None);
        assert_eq!(listed(&filter), all);
    }

    #[test]
    fn escape_leaves_the_type_filter_and_the_row_is_remembered() {
        let mut filter = InstinctFilter::default();
        filter.open_type(&[instinct(3, 2)], &families());
        keys(&mut filter, &[FilterKey::Down, FilterKey::Cancel]);
        assert_eq!((filter.family, filter.is_open()), (None, false));
        assert_eq!(filter.type_row, 1);
    }

    #[test]
    fn the_cost_fields_step_clamp_and_push_each_other() {
        let mut filter = InstinctFilter::default();
        filter.open_cost();
        keys(&mut filter, &[FilterKey::Confirm, FilterKey::Down]);
        assert_eq!(filter.cost.min, COST_LOW);
        keys(&mut filter, &[FilterKey::Up; 4]);
        assert_eq!(filter.cost, CostRange { min: 5, max: 50 });
        keys(&mut filter, &[FilterKey::Confirm, FilterKey::Right]);
        keys(&mut filter, &[FilterKey::Confirm]);
        keys(&mut filter, &[FilterKey::Right; 4]);
        assert_eq!(filter.cost, CostRange { min: 5, max: 10 });
        assert_eq!(listed(&filter), [4, 0x300]);
        keys(&mut filter, &[FilterKey::Right]);
        assert_eq!(filter.cost, CostRange { min: 1, max: 1 });
        keys(
            &mut filter,
            &[FilterKey::Confirm, FilterKey::Left, FilterKey::Confirm],
        );
        keys(&mut filter, &[FilterKey::Left; 6]);
        assert_eq!(filter.cost, CostRange { min: 50, max: 50 });
    }

    #[test]
    fn ok_keeps_cancel_restores_and_unsort_clears_the_cost() {
        let mut filter = InstinctFilter::default();
        let all = listed(&filter);
        let raise_min = [FilterKey::Confirm, FilterKey::Left, FilterKey::Confirm];
        filter.open_cost();
        keys(&mut filter, &raise_min);
        keys(&mut filter, &[FilterKey::Down, FilterKey::Confirm]);
        assert_eq!((filter.cost.min, filter.is_open()), (11, false));
        assert!(filter.cost.is_set());
        assert_eq!(listed(&filter), [7]);

        filter.open_cost();
        assert_eq!(filter.cost_row, CostRow::Ok, "reopens on the last row");
        keys(&mut filter, &[FilterKey::Up]);
        keys(&mut filter, &raise_min);
        assert_eq!(filter.cost.min, 21);
        keys(
            &mut filter,
            &[FilterKey::Down, FilterKey::Down, FilterKey::Confirm],
        );
        assert_eq!(filter.cost.min, 11);

        filter.open_cost();
        keys(&mut filter, &[FilterKey::Down, FilterKey::Confirm]);
        assert_eq!(
            (filter.cost, filter.is_open()),
            (CostRange::default(), false)
        );
        assert_eq!(listed(&filter), all);
    }

    #[test]
    fn the_type_lasts_with_faculties_and_the_cost_with_the_menus() {
        use kuluu_render::hud::menu_navigation::MenuPageId;
        let kind = |page| MenuKind::Provided {
            route: MenuRoute::Customization,
            page,
        };
        let set = || InstinctFilter {
            family: Some(1),
            cost: CostRange { min: 2, max: 50 },
            ..Default::default()
        };
        let mut stack = MenuStack::direct(kind(MenuPageId::ROOT));
        stack.push(kind(FACULTIES_PAGE));
        let mut filter = set();
        filter.open_cost();
        assert!(takes_keys(&filter, &stack));
        filter.follow(Some(&stack));
        assert!(filter.is_open() && filter.family.is_some());
        stack.pop();
        assert!(!takes_keys(&filter, &stack));
        filter.follow(Some(&stack));
        assert_eq!((filter.family, filter.is_open()), (None, false));
        assert_eq!(filter.cost.min, 2);
        filter.follow(None);
        assert_eq!(filter, InstinctFilter::default());
    }
}
