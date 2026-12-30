//! What the auction menus remember: the list's page and row budget, the row of the root
//! and of each category menu, and the state of the item menu's one-step Sort row.

use super::{
    catalog_rows, is_equipment_category, AhScreen, AuctionScreenRoot, AuctionScreenState,
    CATALOG_ROWS, HELP_ITEM_SORT, HELP_ITEM_SORT_RESET, ITEM_MENU_SORT, SALES_SLOTS, SORT_RESET,
};
use crate::hud::list_view::{step_cursor, ListViewport};
use bevy::prelude::*;
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_ui::row_budget::RowBudget;

impl AuctionScreenState {
    pub fn open(&mut self) {
        self.reset();
        self.active = true;
    }

    pub fn close(&mut self) {
        self.reset();
    }

    /// Drops the screen. The item facts are DAT text, and a bid result that arrives after the
    /// screen closes still names its item from them. The kept orders stay for the store, which
    /// reads them again at the next open, and the root and category menus keep their rows.
    fn reset(&mut self) {
        self.remember_menu_row();
        let category_rows = std::mem::take(&mut self.category_rows);
        let item_facts = std::mem::take(&mut self.item_facts);
        let mut sort_memory = std::mem::take(&mut self.sort_memory);
        sort_memory.stale = true;
        *self = AuctionScreenState {
            item_facts,
            sort_memory,
            category_rows,
            root_row: self.root_row,
            screen: AhScreen::Root {
                cursor: self.root_row,
            },
            ..Default::default()
        };
    }

    /// Rows the item list draws and pages by.
    pub fn rows(&self) -> usize {
        self.page_rows.unwrap_or(CATALOG_ROWS)
    }

    /// The first drawn row of the Sales Status list, whose slots fit a full
    /// page.
    pub(super) fn sales_top(&self, cursor: usize) -> usize {
        let mut view = ListViewport::default();
        view.follow_rows(cursor, SALES_SLOTS, self.rows());
        view.start
    }

    /// The first drawn row of the Bid or Sell list.
    pub fn item_top(&self, cursor: usize, total: usize) -> usize {
        let mut view = self.item_view;
        view.follow_rows(cursor, total, self.rows());
        view.start
    }

    /// Up/Down in the Bid and Sell lists: one row, stopping at both ends. The page moves
    /// only when the cursor leaves it.
    pub fn step_items(&mut self, total: usize, down: bool) {
        let rows = self.rows();
        if let AhScreen::Catalog { cursor, .. } | AhScreen::SellList { cursor } = &mut self.screen {
            self.item_view.follow_rows(*cursor, total, rows);
            *cursor = step_cursor(*cursor, total, down);
            self.item_view.follow_rows(*cursor, total, rows);
        }
    }

    /// Left/Right in the Bid and Sell lists: the page moves a page and the cursor keeps
    /// its row on it. A page that cannot move sends the cursor to that end.
    pub fn page_items(&mut self, total: usize, forward: bool) {
        let rows = self.rows();
        if let AhScreen::Catalog { cursor, .. } | AhScreen::SellList { cursor } = &mut self.screen {
            self.item_view.follow_rows(*cursor, total, rows);
            *cursor = self
                .item_view
                .page_rows_keeping_row(*cursor, total, rows, forward);
        }
    }

    /// The category menu at `path`, on the row it was last left on.
    pub fn category_menu(&self, path: Vec<usize>) -> AhScreen {
        let cursor = self.category_rows.get(&path).copied().unwrap_or(0);
        AhScreen::Category { path, cursor }
    }

    /// Keeps the lit row of an open root or category menu.
    pub fn remember_menu_row(&mut self) {
        match &self.screen {
            AhScreen::Root { cursor } => self.root_row = *cursor,
            AhScreen::Category { path, cursor } => {
                self.category_rows.insert(path.clone(), *cursor);
            }
            _ => {}
        }
    }

    /// Sends the root and category menus back to their first rows.
    pub fn forget_menu_rows(&mut self) {
        self.category_rows.clear();
        self.root_row = 0;
        if let AhScreen::Root { cursor } = &mut self.screen {
            *cursor = 0;
        }
    }

    /// The category whose item menu row orders the list at once holds an order.
    fn one_step_order_is_on(&self) -> bool {
        self.browse_leaf_node().is_some_and(|leaf| {
            !is_equipment_category(leaf.id) && self.sort_memory.has_order(leaf.id)
        })
    }

    pub fn item_menu_sort_label(&self) -> &'static str {
        if self.one_step_order_is_on() {
            SORT_RESET
        } else {
            ITEM_MENU_SORT
        }
    }

    pub fn item_menu_sort_help(&self) -> &'static str {
        if self.one_step_order_is_on() {
            HELP_ITEM_SORT_RESET
        } else {
            HELP_ITEM_SORT
        }
    }
}

/// Takes the page from the window's row budget and keeps the Bid list's cursor
/// row on it.
pub(super) fn follow_auction_budget(
    state: Res<SceneState>,
    mut screen: ResMut<AuctionScreenState>,
    budgets: Query<&RowBudget, With<AuctionScreenRoot>>,
) {
    let Ok(budget) = budgets.single() else {
        return;
    };
    let rows = budget.visible();
    let mut view = screen.item_view;
    if let AhScreen::Catalog { cursor, .. } = screen.screen {
        let total = catalog_rows(&screen, &state.snapshot).len();
        view.follow_rows(cursor, total, rows);
    }
    if screen.page_rows != Some(rows) || screen.item_view != view {
        screen.page_rows = Some(rows);
        screen.item_view = view;
    }
}
