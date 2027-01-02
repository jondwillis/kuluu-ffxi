//! The arrow and window keys of the Trade pane: the own offer and, in a player trade, the
//! partner's offer (docs/charts/ui-menus-window-key-panes.md, Trade with a player).

use super::{TradeFocus, TradeState, TRADE_COLS, TRADE_SLOTS};

pub fn focus_up(state: &mut TradeState) {
    if state.offer_locked() {
        if state.focus == TradeFocus::Cancel {
            state.focus = TradeFocus::Ok;
        }
        return;
    }
    state.focus = match state.focus {
        TradeFocus::Gil => TradeFocus::Gil,
        TradeFocus::Slot(i) if i < TRADE_COLS => TradeFocus::Gil,
        TradeFocus::Slot(i) => TradeFocus::Slot(i - TRADE_COLS),
        // OK Up reaches the gil field, as the `menu    trade` nav table says.
        TradeFocus::Ok => TradeFocus::Gil,
        TradeFocus::Cancel => TradeFocus::Ok,
    };
}

/// Down on the lower row of a player's offer reaches the partner's cell under it.
pub fn focus_down(state: &mut TradeState) {
    if state.offer_locked() {
        if state.focus == TradeFocus::Ok {
            state.focus = TradeFocus::Cancel;
        }
        return;
    }
    if let (true, TradeFocus::Slot(i)) = (state.player, state.focus) {
        if i + TRADE_COLS >= TRADE_SLOTS {
            state.in_partner = true;
            state.partner_cell = i % TRADE_COLS;
            return;
        }
    }
    state.focus = match state.focus {
        TradeFocus::Gil => TradeFocus::Ok,
        TradeFocus::Slot(i) if i + TRADE_COLS < TRADE_SLOTS => TradeFocus::Slot(i + TRADE_COLS),
        TradeFocus::Slot(i) => TradeFocus::Slot(i),
        TradeFocus::Ok => TradeFocus::Cancel,
        TradeFocus::Cancel => TradeFocus::Cancel,
    };
}

pub fn focus_left(state: &mut TradeState) {
    if state.offer_locked() {
        return;
    }
    state.focus = match state.focus {
        TradeFocus::Slot(i) if i % TRADE_COLS > 0 => TradeFocus::Slot(i - 1),
        TradeFocus::Ok => TradeFocus::Slot(TRADE_COLS - 1),
        TradeFocus::Cancel => TradeFocus::Slot(TRADE_SLOTS - 1),
        other => other,
    };
}

pub fn focus_right(state: &mut TradeState) {
    if state.offer_locked() {
        return;
    }
    state.focus = match state.focus {
        TradeFocus::Slot(i) if i % TRADE_COLS < TRADE_COLS - 1 => TradeFocus::Slot(i + 1),
        TradeFocus::Slot(i) if i < TRADE_COLS => TradeFocus::Ok,
        TradeFocus::Slot(_) => TradeFocus::Cancel,
        other => other,
    };
}

/// The window key in a player trade: the keys go to the other offer, and no cursor moves.
pub fn switch_offer(state: &mut TradeState) {
    state.in_partner = state.player && !state.in_partner;
}

/// Up on the upper row of the partner's cells reaches the own cell over it. With the own offer
/// locked the keys go back to OK (docs/charts/ui-menus-window-key-panes.md, Trade with a player).
pub fn partner_up(state: &mut TradeState) {
    if state.partner_cell >= TRADE_COLS {
        state.partner_cell -= TRADE_COLS;
    } else {
        state.in_partner = false;
        state.focus = if state.offer_locked() {
            TradeFocus::Ok
        } else {
            TradeFocus::Slot(TRADE_SLOTS - TRADE_COLS + state.partner_cell)
        };
    }
}

pub fn partner_down(state: &mut TradeState) {
    if state.partner_cell + TRADE_COLS < TRADE_SLOTS {
        state.partner_cell += TRADE_COLS;
    }
}

pub fn partner_left(state: &mut TradeState) {
    if !state.partner_cell.is_multiple_of(TRADE_COLS) {
        state.partner_cell -= 1;
    }
}

pub fn partner_right(state: &mut TradeState) {
    if state.partner_cell % TRADE_COLS < TRADE_COLS - 1 {
        state.partner_cell += 1;
    }
}
