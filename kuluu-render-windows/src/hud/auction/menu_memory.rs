//! What the auction menus remember: the Bid list's page, the row of each
//! category menu, and the state of the item menu's one-step Sort row.

use super::{
    is_equipment_category, AhScreen, AuctionScreenState, HELP_ITEM_SORT, HELP_ITEM_SORT_RESET,
    ITEM_MENU_SORT, SORT_RESET,
};
use crate::hud::list_view::step_cursor;

impl AuctionScreenState {
    /// The first drawn row of the Bid list.
    pub fn catalog_top(&self, cursor: usize, total: usize) -> usize {
        let mut view = self.catalog_view;
        view.follow(cursor, total);
        view.start
    }

    /// Up/Down in the Bid list: one row, stopping at both ends. The page moves
    /// only when the cursor leaves it.
    pub fn step_catalog(&mut self, total: usize, down: bool) {
        if let AhScreen::Catalog { cursor, .. } = &mut self.screen {
            self.catalog_view.follow(*cursor, total);
            *cursor = step_cursor(*cursor, total, down);
            self.catalog_view.follow(*cursor, total);
        }
    }

    /// Left/Right in the Bid list: the page moves ten rows and the cursor keeps
    /// its row on it. A page that cannot move sends the cursor to that end.
    pub fn page_catalog(&mut self, total: usize, forward: bool) {
        if let AhScreen::Catalog { cursor, .. } = &mut self.screen {
            self.catalog_view.follow(*cursor, total);
            *cursor = self.catalog_view.page_keeping_row(*cursor, total, forward);
        }
    }

    /// The category menu at `path`, on the row it was last left on.
    pub fn category_menu(&self, path: Vec<usize>) -> AhScreen {
        let cursor = self.category_rows.get(&path).copied().unwrap_or(0);
        AhScreen::Category { path, cursor }
    }

    pub fn remember_category_row(&mut self) {
        if let AhScreen::Category { path, cursor } = &self.screen {
            self.category_rows.insert(path.clone(), *cursor);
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
