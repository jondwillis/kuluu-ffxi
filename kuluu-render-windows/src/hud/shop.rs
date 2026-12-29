//! The NPC shop window.
//!
//! An NPC shop is not an event: LSB's vendors run `showText` then
//! `sendMenu(xi.menuType.SHOP)` (vendor/server/scripts/globals/shop.lua
//! `xi.shop.general`), and the server refuses SHOP_BUY outright while the
//! character is InEvent (vendor/server/src/map/packets/c2s/0x083_shop_buy.cpp
//! validate). There is likewise no close-shop packet the server handles, so the
//! window opens on s2c 0x03E and closes entirely on the client's say-so.
//! Unverified: that the reference sends nothing on close. Check: capture its
//! packets while a shop closes. The server may pop the list with s2c 0x040, which
//! returns the window to the Buy/Sell picker without closing it; the rows stay for
//! a later Buy selection.
//!
//! The reference opens `shopmain` for the Buy/Sell picker and `shop` for the Buy
//! list (docs/packet-handlers-implement-846d-w4-20261220.json), and its menu set
//! also names `shopbuy` and `shopsell`
//! (docs/feature-census-menu-telemetry.json). Modelled here is the Buy/Sell picker
//! parented over a ware list and a per-side confirm box.

use crate::hud::list_hover::ListHover;
use crate::hud::style::pt;
use crate::hud::tinted_text::{add_tinted_text, write_game_text, TintedText};
use bevy::input::mouse::MouseWheel;
use bevy::picking::events::PointerPress;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::ui::RelativeCursorPosition;
use kuluu_render_ui::row_budget::{
    BudgetCard, BudgetFixed, BudgetFrame, BudgetSlot, RowBudget, UncutCard,
};
use kuluu_snapshot::{GuildWare, SceneSnapshot, ShopItem, ShopSale};

use crate::hud::bazaar_view::group_digits;
use crate::hud::delivery::current_gil;
use crate::hud::detail_badges::{spawn_title_row, DetailBadges, TitleInset};
use crate::hud::item_dat_root::{ItemDatRoot, ItemIconCache};
use crate::hud::item_screen::{
    detail_body_text, detail_card_frame, detail_card_text, spawn_detail_icon, DETAIL_ICON_GAP_PX,
};
use crate::hud::item_ui::{self, set_icon, theme, transparent_placeholder};
use crate::hud::layout::{HudPlace, HudRegion};
use crate::hud::list_view::{self, name_color, row_color, ListViewport, LIST_ROWS};
use crate::hud::menu_list::{self, MenuList, MenuListRow};
use crate::hud::stack_count::{self, StackCount, StackCountPart};
use crate::hud::style;
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_core::target_state::TargetMarksHidden;

/// `ShopNo` in c2s 0x083 SHOP_BUY, which the server declares and does not read
/// (vendor/server/src/map/packets/c2s/0x083_shop_buy.h). Unverified: the value the
/// reference sends. Check: capture its SHOP_BUY.
pub const SHOP_NO: u16 = 0;

/// How far the player may drift from the vendor before the window closes. LSB
/// accepts a Trigger only within 6 yalms of the NPC
/// (vendor/server/src/map/packets/c2s/0x01a_action.cpp Trigger), so past that
/// the conversation that opened the shop could not have started either.
pub const VENDOR_RANGE_YALMS: f32 = 6.0;

/// Which side of the shop the ware list is showing (unverified lead: the reference's `shopbuy` /
/// `shopsell`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ShopMode {
    #[default]
    Buy,
    Sell,
}

impl ShopMode {
    pub fn label(self) -> &'static str {
        match self {
            ShopMode::Buy => "Buy",
            ShopMode::Sell => "Sell",
        }
    }

    pub const ROWS: [ShopMode; 2] = [ShopMode::Buy, ShopMode::Sell];
}

/// What the cursor is driving. Cancel unwinds exactly one level per press, and
/// cancelling out of [`ShopFocus::Menu`] is what closes the shop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ShopFocus {
    /// The Buy/Sell picker (`shopmain`).
    #[default]
    Menu,
    /// The ware list (buy) or the sellable-inventory list (sell).
    List,
    /// Sizing a stack before committing to it.
    Quantity,
    /// The Buy/Cancel or Sell/Cancel answers.
    Confirm,
}

/// One row of whichever list the current [`ShopMode`] shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShopRow {
    /// Shop table index (buy) or LOC_INVENTORY slot (sell).
    pub index: u8,
    pub item_no: u16,
    /// Unit price for a buy row; 0 on a sell row, whose price the server only
    /// reveals in the 0x03D appraisal
    /// (vendor/server/src/map/packets/s2c/0x03d_shop_sell.cpp).
    pub price: u32,
    /// Held quantity for a sell row. On a guild buy row, the units the shop
    /// holds. 0 on a regular buy row, where stock is unlimited.
    pub quantity: u32,
    /// False for a sell row that the shop does not take, and for a guild buy
    /// row that is sold out. The row is listed in grey and Enter does nothing
    /// on it.
    pub sellable: bool,
    /// The guild rank a regular-shop buy row requires, from the 0x03C row's
    /// Skill and GuildInfo fields. `None` on sell rows and on rows with no
    /// craft rank requirement.
    pub guild_rank: Option<GuildRank>,
}

/// The craft guild rank a regular-shop buy row requires. A row whose shown
/// rank is above the player's rank in `craft` is dim and ignores Enter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GuildRank {
    /// Craft skill id from the 0x03C row's Skill field, 48..=57.
    pub craft: u8,
    /// 0-based rank from GuildInfo / 100 - 1, Amateur at 0.
    pub rank: u8,
}

/// The guild rank a 0x03C row requires. Skill holds a craft skill id (48..=57)
/// and GuildInfo holds (rank + 1) * 100; other Skill values (a job
/// restriction, Skill >= 64) carry no guild rank. GuildInfo below 100 has no
/// observed meaning and reads as no requirement.
pub fn guild_rank_of(skill: u16, guild_info: u16) -> Option<GuildRank> {
    let craft = u8::try_from(skill).ok()?;
    if !crate::hud::status_panel::CRAFT_SKILL_IDS.contains(&craft) || guild_info < 100 {
        return None;
    }
    let rank = u8::try_from(guild_info / 100 - 1).unwrap_or(u8::MAX);
    Some(GuildRank { craft, rank })
}

/// The rank word a Buy row draws: rank 0 (Amateur) draws no word; rank 1 and
/// up always draws its word, even when the player holds the rank.
pub fn guild_rank_word(rank: u8) -> Option<&'static str> {
    if rank == 0 {
        None
    } else {
        crate::hud::status_panel::craft_rank_name(rank)
    }
}

/// The player's 0-based rank in `craft` from the 0x062 skill table. A craft
/// the table has not reported reads as Amateur.
pub fn player_craft_rank(snap: &SceneSnapshot, craft: u8) -> u8 {
    snap.skill_base
        .get(usize::from(craft))
        .map_or(0, |&raw| crate::hud::status_panel::craft_rank(raw))
}

/// Whether a Buy row requires a guild rank above the player's rank in the
/// craft its Skill field names. Skill level does not count.
pub fn rank_locked(row: &ShopRow, snap: &SceneSnapshot) -> bool {
    row.guild_rank
        .is_some_and(|req| req.rank > player_craft_rank(snap, req.craft))
}

/// `item_no` of the guild sell list's first row, "Select from your
/// inventory.", which opens the player's whole inventory. No item has number
/// 0, so the row cannot be mistaken for a ware.
pub const INVENTORY_ROW_ITEM: u16 = 0;

/// Label of [`INVENTORY_ROW_ITEM`].
pub const INVENTORY_ROW_LABEL: &str = "Select from your inventory.";

/// Which list a guild's Sell side shows. The reference opens on the guild's
/// sell list headed by [`INVENTORY_ROW_LABEL`]; that row opens the whole
/// inventory, and a ware the player holds opens the inventory filtered to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GuildSellView {
    #[default]
    Merchandise,
    /// The whole inventory.
    Inventory,
    /// The inventory stacks of one ware.
    Item(u16),
}

/// A price the server has quoted for one of the player's stacks (s2c 0x03D,
/// vendor/server/src/map/packets/s2c/0x03d_shop_sell.cpp).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Appraisal {
    pub item_index: u8,
    pub item_no: u16,
    pub unit_price: u32,
}

/// Which of the window's three cursors a pointer is over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShopRegion {
    /// The Buy/Sell picker.
    Menu,
    /// A drawn row of the ware list, numbered within the page.
    List,
    /// The confirm box: slot 0 is Buy/Sell, slot 1 is Cancel.
    Confirm,
}

/// This screen's item detail badge row (kuluu-next-zdd.14.3).
#[derive(Component)]
pub(crate) struct ShopDetailBadges;

/// A row the pointer can reach.
#[derive(Component, Clone, Copy)]
pub struct ShopHotRow {
    pub region: ShopRegion,
    pub slot: usize,
}

/// A row the player clicked or tapped. The client answers it exactly as if
/// they had moved the cursor there and pressed Enter.
#[derive(Message, Debug, Clone, Copy)]
pub struct ShopRowActivated {
    pub region: ShopRegion,
    pub slot: usize,
}

/// Cursor + in-flight transaction state. The stock itself lives in the
/// snapshot; this resource is the part the player is moving around.
#[derive(Resource, Debug, Clone)]
pub struct ShopScreenState {
    pub mode: ShopMode,
    pub focus: ShopFocus,
    /// Cursor into the Buy/Sell picker.
    pub menu_cursor: usize,
    /// Cursor into the list the active mode shows.
    pub cursor: usize,
    /// First row the list is drawing.
    pub viewport: ListViewport,
    /// Rows the window has room for. `None` before a layout measured it.
    pub page_rows: Option<usize>,
    /// Every price the server has quoted since the list opened. The reference
    /// shows a quote on each row of that item while the list is up.
    pub appraised: Vec<Appraisal>,
    pub quantity: Option<StackCount>,
    /// A buy the player has sized, awaiting the Buy or Cancel answer.
    pub pending_buy: Option<PendingBuy>,
    /// A sale the player has sized: inventory slot, item and count.
    pub pending_sell: Option<(u8, u16, u32)>,
    /// The guild merchant a sized guild sale belongs to. The sale is sent
    /// with it, so a window another merchant replaced refuses the sale.
    pub sale_vendor: Option<u32>,
    /// The list a guild's Sell side shows.
    pub guild_sell: GuildSellView,

    /// The client has closed the window but the snapshot still carries the
    /// stock: `CloseShop` has to reach the session and the cleared state has to
    /// come back, which is several frames. Without this latch the sync system
    /// sees a live shop with the cursor back in the world and immediately
    /// reopens it, so the window and its help bar strobe until the round trip
    /// lands. Cleared when the snapshot's shop finally goes away.
    pub dismissed: bool,

    /// The `ShopState::list_reset` count the screen has already answered. A
    /// newer count returns the screen to the Buy/Sell picker once.
    pub seen_list_reset: u32,

    /// True selects Buy/Sell; false selects Cancel.
    pub confirm_yes: bool,

    /// The Buy/Sell side last entered this session. Reopening the shop
    /// restores the picker cursor to it (kuluu-next-5s9k); logout and zone
    /// changes clear it.
    pub last_side: Option<ShopMode>,
}

impl Default for ShopScreenState {
    fn default() -> Self {
        Self {
            mode: ShopMode::default(),
            focus: ShopFocus::default(),
            menu_cursor: 0,
            cursor: 0,
            viewport: ListViewport::default(),
            page_rows: None,
            appraised: Vec::new(),
            quantity: None,
            pending_buy: None,
            pending_sell: None,
            sale_vendor: None,
            guild_sell: GuildSellView::default(),
            dismissed: false,
            seen_list_reset: 0,
            confirm_yes: CONFIRM_DEFAULT_YES,
            last_side: None,
        }
    }
}

/// Each prompt starts on Cancel; a previous selection cannot authorize another transaction.
pub const CONFIRM_DEFAULT_YES: bool = false;

/// A purchase the player has sized but not yet confirmed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PendingBuy {
    pub shop_index: u8,
    pub item_no: u16,
    pub quantity: u32,
    pub total_gil: u32,
}

impl ShopScreenState {
    /// Fresh state for a newly opened shop: the Buy/Sell picker has the cursor.
    pub fn opened() -> Self {
        Self::default()
    }

    /// Close the window but keep the Buy/Sell side last entered, so the same
    /// session reopens on it.
    pub fn reset(&mut self) {
        let last_side = self.last_side;
        *self = Self {
            last_side,
            ..Self::default()
        };
        self.menu_cursor = last_side
            .and_then(|side| ShopMode::ROWS.iter().position(|m| *m == side))
            .unwrap_or(0);
    }

    /// End the shop session: the remembered Buy/Sell side goes with it.
    pub fn reset_session(&mut self) {
        *self = Self::default();
    }

    /// Give up the window without forgetting that we did. Everything else
    /// resets; [`Self::dismissed`] stays set until the snapshot catches up.
    pub fn dismiss(&mut self) {
        self.reset();
        self.dismissed = true;
    }

    /// Rows the list draws and pages by.
    pub fn rows(&self) -> usize {
        self.page_rows.unwrap_or(LIST_ROWS)
    }

    fn follow(&mut self, len: usize) {
        self.viewport.follow_rows(self.cursor, len, self.rows());
    }

    /// Up/Down: one row, clamped at both ends (the reference item lists do not
    /// wrap). Leaving the drawn page scrolls it by a single row, leaving the
    /// cursor on the edge row.
    pub fn move_cursor(&mut self, dy: i32, len: usize) {
        if len == 0 {
            return;
        }
        self.set_cursor(
            (self.cursor as i32 + dy).clamp(0, len as i32 - 1) as usize,
            len,
        );
    }

    /// Put the cursor on a row the player named outright (a click, a wheel
    /// notch), dragging the page after it.
    pub fn set_cursor(&mut self, cursor: usize, len: usize) {
        if len == 0 {
            return;
        }
        self.cursor = cursor.min(len - 1);
        self.follow(len);
    }

    /// Left/Right: cursor and page both step a whole page, each clamped on its
    /// own, so the cursor keeps its offset within the page except where the
    /// clamp bites. Observed sequence (cursor/page): 10/1 -> 20/11 -> 30/21.
    pub fn page(&mut self, dx: i32, len: usize) {
        if len == 0 {
            return;
        }
        let forward = dx > 0;
        self.cursor = crate::hud::menu::page_cursor(self.cursor, len, self.rows(), forward);
        self.viewport.page_by(forward, len, self.rows());
        self.follow(len);
    }

    pub fn record_appraisal(&mut self, sale: &ShopSale) {
        let quote = Appraisal {
            item_index: sale.item_index,
            item_no: sale.item_no,
            unit_price: sale.unit_price,
        };
        match self
            .appraised
            .iter_mut()
            .find(|a| a.item_no == quote.item_no)
        {
            Some(existing) => *existing = quote,
            None => self.appraised.push(quote),
        }
    }

    /// Keep quotes only for items the list still holds. A quote stays on the
    /// remaining stacks of its item and goes when the last unit sells.
    pub fn retain_appraisals(&mut self, rows: &[ShopRow]) {
        self.appraised
            .retain(|quote| rows.iter().any(|row| row.item_no == quote.item_no));
    }

    /// What the server said one of this row's item is worth, if it has said.
    /// One quote prices every stack of the item.
    pub fn appraised_price(&self, row: &ShopRow) -> Option<u32> {
        self.appraised
            .iter()
            .find(|a| a.item_no == row.item_no)
            .map(|a| a.unit_price)
    }

    pub fn move_menu_cursor(&mut self, dy: i32) {
        let n = ShopMode::ROWS.len() as i32;
        self.menu_cursor = (self.menu_cursor as i32 + dy).rem_euclid(n) as usize;
    }

    pub fn menu_mode(&self) -> ShopMode {
        ShopMode::ROWS[self.menu_cursor.min(ShopMode::ROWS.len() - 1)]
    }

    /// Enter the list for the highlighted picker row. Quotes belong to the list
    /// that collected them, so opening one starts with none.
    pub fn enter_list(&mut self) {
        self.mode = self.menu_mode();
        self.last_side = Some(self.mode);
        self.focus = ShopFocus::List;
        self.cursor = 0;
        self.viewport = ListViewport::default();
        self.appraised.clear();
        self.quantity = None;
        self.pending_buy = None;
        self.guild_sell = GuildSellView::Merchandise;
    }

    /// Show another guild sell list with the cursor on `cursor`.
    pub fn show_guild_sell(&mut self, view: GuildSellView, cursor: usize, len: usize) {
        self.guild_sell = view;
        self.cursor = 0;
        self.viewport = ListViewport::default();
        self.set_cursor(cursor, len);
    }

    /// Return to the Buy/Sell picker without closing the window. A server
    /// list pop (s2c 0x040) drops the open list's quotes and any half-made
    /// transaction, as the reference menu pop does; the picker cursor stays
    /// where the player left it.
    pub fn return_to_menu(&mut self) {
        self.focus = ShopFocus::Menu;
        self.cursor = 0;
        self.viewport = ListViewport::default();
        self.appraised.clear();
        self.quantity = None;
        self.pending_buy = None;
        self.pending_sell = None;
        self.sale_vendor = None;
        self.guild_sell = GuildSellView::Merchandise;
        self.confirm_yes = CONFIRM_DEFAULT_YES;
    }

    /// Open the answers with the cursor on Cancel.
    pub fn enter_confirm(&mut self) {
        self.focus = ShopFocus::Confirm;
        self.confirm_yes = CONFIRM_DEFAULT_YES;
    }

    /// Keep the cursor inside a list the server or the player's bag shrank.
    /// An empty list returns to the picker unless `hold_empty`: a guild list
    /// still on its way, or a guild inventory list, which the reference kept
    /// open and empty after selling the last of its ware.
    pub fn clamp(&mut self, len: usize, hold_empty: bool) {
        self.cursor = self.cursor.min(len.saturating_sub(1));
        self.follow(len);
        if len == 0 && hold_empty {
            if matches!(self.focus, ShopFocus::Quantity) {
                self.quantity = None;
                self.focus = ShopFocus::List;
            }
            return;
        }
        if len == 0 && matches!(self.focus, ShopFocus::List | ShopFocus::Quantity) {
            self.focus = ShopFocus::Menu;
            self.quantity = None;
            self.pending_buy = None;
        }
    }

    pub fn stage_buy(&mut self, row: &ShopRow, quantity: u32) -> PendingBuy {
        let buy = PendingBuy {
            shop_index: row.index,
            item_no: row.item_no,
            quantity,
            total_gil: row.price.saturating_mul(quantity),
        };
        self.quantity = None;
        self.pending_buy = Some(buy);
        self.enter_confirm();
        buy
    }
}

/// The rows the active mode lists. Buy rows come straight from the shop's
/// stock; sell rows are LOC_INVENTORY without gil. The reference lists gear
/// that it does not take in grey (docs/shop-transaction-observations.json);
/// here those are locked slots and items the server refuses to appraise
/// (`@FLAG_NOSALE`).
pub fn rows_for(mode: ShopMode, snap: &SceneSnapshot) -> Vec<ShopRow> {
    match mode {
        ShopMode::Buy => snap
            .shop
            .as_ref()
            .map(|shop| match shop.guild.as_ref() {
                Some(guild) => guild
                    .stock
                    .iter()
                    .enumerate()
                    .map(|(index, ware)| guild_buy_row(index, ware))
                    .collect(),
                None => shop.items.iter().map(buy_row).collect(),
            })
            .unwrap_or_default(),
        ShopMode::Sell if is_guild(snap) => guild_sell_rows(GuildSellView::Merchandise, snap),
        ShopMode::Sell => snap
            .inventory_main()
            .iter()
            .filter(|it| {
                it.index != 0 && it.item_no != 0 && it.item_no != ffxi_proto::map::GIL_ITEM_NO
            })
            .map(|it| ShopRow {
                index: it.index,
                item_no: it.item_no,
                price: 0,
                quantity: it.quantity,
                sellable: !it.locked && ffxi_vocab::item_flags::sellable(it.item_no),
                guild_rank: None,
            })
            .collect(),
    }
}

/// The rows the screen's list shows: [`rows_for`] its mode, or the guild
/// sell list the screen has open.
pub fn screen_rows(screen: &ShopScreenState, snap: &SceneSnapshot) -> Vec<ShopRow> {
    match screen.mode {
        ShopMode::Sell if is_guild(snap) => guild_sell_rows(screen.guild_sell, snap),
        mode => rows_for(mode, snap),
    }
}

/// Whether the screen's list stays up while empty; see
/// [`ShopScreenState::clamp`].
pub fn holds_empty_list(screen: &ShopScreenState, snap: &SceneSnapshot) -> bool {
    let Some(guild) = snap.shop.as_ref().and_then(|shop| shop.guild.as_ref()) else {
        return false;
    };
    match screen.mode {
        ShopMode::Buy => !guild.complete,
        ShopMode::Sell => true,
    }
}

/// Whether a guild merchant opened the window.
pub fn is_guild(snap: &SceneSnapshot) -> bool {
    snap.shop.as_ref().is_some_and(|shop| shop.guild.is_some())
}

/// A guild's Sell side. On the guild's list, [`INVENTORY_ROW_ITEM`] heads the
/// wares, and a ware the player holds no unlocked stack of is listed dim: the
/// reference listed Wolf Hide dim before the player bought one and bright
/// after. A row's index there is the ware's place in the list. The inventory
/// lists carry slots and the guild's price. The whole inventory lists every
/// stack: one the guild does not buy is dim and has no price.
fn guild_sell_rows(view: GuildSellView, snap: &SceneSnapshot) -> Vec<ShopRow> {
    let Some(guild) = snap.shop.as_ref().and_then(|shop| shop.guild.as_ref()) else {
        return Vec::new();
    };
    let stacks = || {
        snap.inventory_main().iter().filter(|it| {
            it.index != 0 && it.item_no != 0 && it.item_no != ffxi_proto::map::GIL_ITEM_NO
        })
    };
    let price_of = |item_no: u16| {
        guild
            .sell
            .iter()
            .find(|ware| ware.item_no == item_no)
            .map(|ware| ware.price)
    };
    let stack_row = |it: &kuluu_snapshot::InventoryItem| ShopRow {
        index: it.index,
        item_no: it.item_no,
        price: price_of(it.item_no).unwrap_or(0),
        quantity: it.quantity,
        sellable: !it.locked && price_of(it.item_no).is_some(),
        guild_rank: None,
    };
    match view {
        GuildSellView::Merchandise => {
            let held = |item_no: u16| -> u32 {
                stacks()
                    .filter(|it| it.item_no == item_no && !it.locked)
                    .map(|it| it.quantity)
                    .sum()
            };
            std::iter::once(ShopRow {
                index: 0,
                item_no: INVENTORY_ROW_ITEM,
                price: 0,
                quantity: 0,
                sellable: true,
                guild_rank: None,
            })
            .chain(guild.sell.iter().enumerate().map(|(index, ware)| {
                let quantity = held(ware.item_no);
                ShopRow {
                    index: u8::try_from(index).unwrap_or(u8::MAX),
                    item_no: ware.item_no,
                    price: ware.price,
                    quantity,
                    sellable: quantity > 0,
                    guild_rank: None,
                }
            }))
            .collect()
        }
        GuildSellView::Inventory => stacks().map(stack_row).collect(),
        GuildSellView::Item(item_no) => stacks()
            .filter(|it| it.item_no == item_no)
            .map(stack_row)
            .collect(),
    }
}

/// A row of a guild's buy list. The row index is the ware's place in the
/// listing, which is how the session finds the item for the purchase.
fn guild_buy_row(index: usize, ware: &GuildWare) -> ShopRow {
    ShopRow {
        index: u8::try_from(index).unwrap_or(u8::MAX),
        item_no: ware.item_no,
        price: ware.price,
        quantity: u32::from(ware.count),
        sellable: ware.count > 0,
        guild_rank: None,
    }
}

fn buy_row(item: &ShopItem) -> ShopRow {
    ShopRow {
        index: item.shop_index,
        item_no: item.item_no,
        price: item.price,
        quantity: 0,
        sellable: true,
        guild_rank: guild_rank_of(item.skill, item.guild_info),
    }
}

/// Retail's confirmation wording, e.g.
/// `Purchase 12 crystals for 1,200 gil?`.
/// The help bar's title and line, or `None` while the Buy/Sell picker has
/// focus: the reference shows no help bar there. The count control and the
/// answers keep the list's title and line.
/// The retail wording is unverified.
pub fn help_bar_content(state: &ShopScreenState, snap: &SceneSnapshot) -> Option<(String, String)> {
    let (title, hint) = match state.focus {
        ShopFocus::Menu => return None,
        ShopFocus::List | ShopFocus::Quantity | ShopFocus::Confirm => (
            if is_guild(snap) {
                GUILD_SHOP_TITLE
            } else {
                SHOP_TITLE
            },
            match state.mode {
                ShopMode::Buy => HELP_BUY,
                // The reference's guild sell lists leave the line blank; the
                // count control and the answers say "Sell merchandise.".
                ShopMode::Sell if is_guild(snap) && state.focus == ShopFocus::List => "",
                ShopMode::Sell => HELP_SELL,
            },
        ),
    };
    Some((title.to_string(), hint.to_string()))
}

const SHOP_TITLE: &str = "Shop";
const GUILD_SHOP_TITLE: &str = "Guild Shop";
const HELP_BUY: &str = "Purchase merchandise.";
const HELP_SELL: &str = "Sell merchandise.";

#[derive(Component)]
pub struct ShopPanel;

#[derive(Clone, Copy, PartialEq, Eq)]
enum ShopTextRole {
    RowName(usize),
    RowPrice(usize),
    /// The guild rank word a Buy row requires; empty on rows with none.
    RowRank(usize),
    /// The reference swaps the Current Gil label and figure for the count
    /// control while a stack is sized.
    Count(StackCountPart),
    DetailName,
    DetailBody,
}

#[derive(Component, Clone, Copy)]
pub(crate) struct ShopText(ShopTextRole);

#[derive(Component, Clone, Copy)]
pub(crate) struct ShopRowIcon(usize);

/// The cursor bar of list row `n`.
#[derive(Component, Clone, Copy)]
pub(crate) struct ShopRowBar(usize);

#[derive(Component)]
pub(crate) struct ShopDetailIcon;

/// The box of the detail icon's plate, hidden while no item is described.
#[derive(Component)]
pub(crate) struct ShopDetailPlate;

/// The guild rank cell of a list row.
#[derive(Component)]
pub(crate) struct ShopRankColumn;

/// The framed box the ware list lives in; the wheel scrolls the list under the
/// pointer, so it has to know where that box is.
#[derive(Component)]
pub(crate) struct ShopListBox;

/// The Current Gil box, which also holds the quantity picker.
#[derive(Component)]
pub(crate) struct ShopGilBox;

/// The quantity picker's box over the Current Gil box.
#[derive(Component)]
pub(crate) struct ShopQuantityBox;

/// A menu list of the shop: the Buy/Sell picker or the Buy/Cancel and
/// Sell/Cancel answers.
#[derive(Component, Clone, Copy)]
pub(crate) struct ShopList(ShopRegion);

#[derive(Component)]
pub(crate) struct ShopScrollTrack;

#[derive(Component)]
pub(crate) struct ShopScrollThumb;

/// The share of the shared list pane that the ware list takes on a shop with no
/// guild rank; [`RANK_COLUMN_PX`] adds to it on a shop that names one.
const PLAIN_LIST_SHARE: f32 = 0.75;
const PLAIN_LIST_WIDTH: style::Length = style::space::LIST_PANE_WIDTH.times(PLAIN_LIST_SHARE);
const GIL_BOX_MIN_HEIGHT_PX: f32 = 56.0;
/// Right-aligned guild rank column at the list's right edge, drawn only while a
/// row names a rank.
const RANK_COLUMN_PX: f32 = 108.0;
/// Detail body lines, matching the rows `item_detail::detail_rows` composes.
const DETAIL_LINES: usize = 4;
/// Slot of the Buy or Sell answer in the confirm list; Cancel follows it.
pub const CONFIRM_YES_SLOT: usize = 0;

pub(crate) fn spawn_shop_panel(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let placeholder = transparent_placeholder(&mut images);

    // The ware list, with the gil box and the item detail under it.
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            ShopPanel,
            RowBudget::new(LIST_ROWS, list_view::ROW_HEIGHT_PX),
            super::item_screen::CoversCompassClock,
            HudPlace::at(HudRegion::LeftStack),
            Node {
                row_gap: list_view::UNDER_LIST_ROW_GAP.val(),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::FlexStart,
                display: Display::None,
                ..default()
            },
            GlobalZIndex(item_ui::WINDOW_Z),
        ))
        .with_children(|root| {
            let (mut n, bg, bd) = list_view::scrolled_list_box_frame();
            n.width = PLAIN_LIST_WIDTH.val();
            root.spawn((
                n,
                bg,
                bd,
                ShopListBox,
                BudgetFrame,
                RelativeCursorPosition::default(),
            ))
            .with_children(|p| {
                list_view::spawn_scrolled_rows(p, ShopScrollTrack, ShopScrollThumb, |list| {
                    for i in 0..LIST_ROWS {
                        list_view::spawn_compact_item_row(
                            list,
                            placeholder.clone(),
                            ShopHotRow {
                                region: ShopRegion::List,
                                slot: i,
                            },
                            ShopRowBar(i),
                            ShopRowIcon(i),
                            (),
                            ShopText(ShopTextRole::RowName(i)),
                        )
                        .insert(BudgetSlot(i))
                        .with_children(|row| {
                            row.spawn(list_view::slanted_value(ShopText(ShopTextRole::RowPrice(
                                i,
                            ))));
                            row.spawn((ShopRankColumn, rank_column()))
                                .with_children(|cell| {
                                    cell.spawn(rank_text(ShopText(ShopTextRole::RowRank(i))));
                                });
                        });
                    }
                });
            });

            root.spawn((
                BudgetFixed(list_view::UNDER_LIST_ROW_GAP.pt()),
                Node {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::FlexStart,
                    column_gap: list_view::UNDER_LIST_COLUMN_GAP.val(),
                    ..default()
                },
            ))
            .with_children(|under| {
                super::gil_panel::spawn_current_gil_marked(
                    under,
                    style::space::PANEL_WIDTH.val(),
                    GIL_BOX_MIN_HEIGHT_PX,
                    ShopGilBox,
                    (),
                    |g| {
                        // The quantity picker covers the balance while a stack is sized.
                        super::exchange_panes::spawn_gil_cover(g, ShopQuantityBox, |b| {
                            stack_count::spawn(b, |part| ShopText(ShopTextRole::Count(part)));
                        });
                    },
                );

                let (mut n, bg, bd) = detail_card_frame();
                n.display = Display::Flex;
                n.flex_direction = FlexDirection::Row;
                n.column_gap = pt(DETAIL_ICON_GAP_PX);
                under.spawn((n, bg, bd)).with_children(|d| {
                    d.spawn((
                        ShopDetailPlate,
                        Node {
                            flex_shrink: 0.0,
                            ..default()
                        },
                    ))
                    .with_children(|slot| {
                        spawn_detail_icon(
                            slot,
                            (ShopDetailIcon, ImageNode::new(placeholder.clone())),
                        );
                    });
                    d.spawn(Node {
                        flex_direction: FlexDirection::Column,
                        flex_grow: 1.0,
                        flex_basis: pt(0.0),
                        min_width: pt(0.0),
                        ..default()
                    })
                    .with_children(|t| {
                        spawn_title_row(t, TitleInset::CARD, ShopDetailBadges, |title| {
                            title.spawn(detail_card_text(ShopText(ShopTextRole::DetailName)));
                        });
                        t.spawn((
                            detail_body_text(ShopText(ShopTextRole::DetailBody)),
                            TintedText::default(),
                        ));
                    });
                });
            });
        });

    // The picker and the answers stand on the chat log, one at a time.
    for (region, slots) in [
        (ShopRegion::Menu, ShopMode::ROWS.len()),
        (ShopRegion::Confirm, 2),
    ] {
        let (list, mut n, bg, bd) = menu_list::frame();
        n.margin = UiRect::bottom(style::space::GUTTER.val());
        let answers = commands
            .spawn((
                kuluu_render_core::components::InGameEntity,
                ShopList(region),
                // The reference draws no compass or clock from the Buy/Sell
                // menu on.
                super::item_screen::CoversCompassClock,
                HudPlace::at(HudRegion::AboveChat),
                list,
                n,
                bg,
                bd,
                GlobalZIndex(item_ui::WINDOW_Z),
            ))
            .with_children(|p| {
                menu_list::spawn_slots(p, slots, |row, slot| {
                    row.insert(ShopHotRow { region, slot });
                });
            })
            .id();
        if region == ShopRegion::Confirm {
            commands.entity(answers).insert((BudgetCard, UncutCard));
        }
    }
}

/// A row's guild rank cell: a fixed column at the list's right edge, with the
/// word held against its right side so the price keeps its place on every row
/// of a shop that names a rank. [`size_shop_list`] hides it, and narrows the
/// list, on a shop with no rank words.
fn rank_column() -> impl Bundle {
    Node {
        display: Display::None,
        width: pt(RANK_COLUMN_PX),
        flex_shrink: 0.0,
        justify_content: JustifyContent::FlexEnd,
        ..default()
    }
}

/// The rank word inside [`rank_column`].
fn rank_text(mark: impl Bundle) -> impl Bundle {
    (
        mark,
        Text::new(""),
        list_view::slanted_value_style(),
        TextColor(theme::TEXT),
        TextLayout {
            justify: Justify::Right,
            linebreak: LineBreak::NoWrap,
        },
    )
}

/// The Buy/Sell picker, drawn only while it has focus. A side with an empty
/// list is dim, because choosing it returns to the picker.
fn picker_list(screen: &ShopScreenState, snap: &SceneSnapshot) -> Option<MenuList> {
    matches!(screen.focus, ShopFocus::Menu).then(|| MenuList {
        question: None,
        rows: ShopMode::ROWS
            .iter()
            .map(|mode| MenuListRow {
                // A guild fetches each list when its side is chosen; the
                // reference offered both sides before either list arrived.
                enabled: is_guild(snap) || !rows_for(*mode, snap).is_empty(),
                ..MenuListRow::pill(mode.label())
            })
            .collect(),
        cursor: Some(screen.menu_cursor),
        focused: true,
    })
}

/// The Buy/Cancel or Sell/Cancel answers. The reference asks no question
/// and states no total.
fn confirm_list(screen: &ShopScreenState) -> Option<MenuList> {
    if !matches!(screen.focus, ShopFocus::Confirm) {
        return None;
    }
    Some(MenuList {
        question: None,
        rows: vec![
            MenuListRow::pill(screen.mode.label()),
            MenuListRow::pill("Cancel"),
        ],
        cursor: Some(if screen.confirm_yes {
            CONFIRM_YES_SLOT
        } else {
            CONFIRM_YES_SLOT + 1
        }),
        focused: true,
    })
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub(super) fn update_shop_panel_system(
    state: Res<SceneState>,
    screen: Res<ShopScreenState>,
    dat_root: Res<ItemDatRoot>,
    mut icon_cache: ResMut<ItemIconCache>,
    mut images: ResMut<Assets<Image>>,
    mut badges_q: Query<&mut DetailBadges, With<ShopDetailBadges>>,
    mut panel_q: Query<
        &mut Node,
        (
            With<ShopPanel>,
            Without<ShopText>,
            Without<ShopRowIcon>,
            Without<ShopList>,
            Without<ShopGilBox>,
        ),
    >,
    mut lists: Query<
        (&ShopList, &mut Node, &mut MenuList),
        (Without<ShopRowIcon>, Without<ShopGilBox>),
    >,
    mut gil_box: Query<&mut Visibility, (With<ShopGilBox>, Without<ShopRowBar>)>,
    mut quantity_box: Query<
        &mut Node,
        (
            With<ShopQuantityBox>,
            Without<ShopGilBox>,
            Without<ShopRowIcon>,
            Without<ShopList>,
            Without<ShopPanel>,
        ),
    >,
    mut bars: Query<(&ShopRowBar, &mut Visibility)>,
    mut text_q: Query<
        (
            &ShopText,
            &mut Text,
            Option<&mut TintedText>,
            &mut TextColor,
            Option<&mut BackgroundColor>,
        ),
        Without<ShopRowIcon>,
    >,
    mut icon_q: Query<(&ShopRowIcon, &mut Node, &mut ImageNode), Without<ShopDetailIcon>>,
    mut detail_icon_q: Query<&mut ImageNode, With<ShopDetailIcon>>,
) {
    let Ok(mut panel) = panel_q.single_mut() else {
        return;
    };
    let snap: &SceneSnapshot = &state.snapshot;
    let open = shop_open(&state, &screen);
    for (list, mut node, mut drawn) in &mut lists {
        let want = open
            .then(|| match list.0 {
                ShopRegion::Confirm => confirm_list(&screen),
                _ => picker_list(&screen, snap),
            })
            .flatten();
        menu_list::present(&mut node, &mut drawn, want);
    }
    // The picker stands alone: the list opens once a side is chosen.
    let list_active = open && !matches!(screen.focus, ShopFocus::Menu);
    let display = |shown: bool| {
        if shown {
            Display::Flex
        } else {
            Display::None
        }
    };
    if panel.display != display(list_active) {
        panel.display = display(list_active);
    }
    if !list_active {
        return;
    }
    // The answers take the place of the purse. It keeps its space, so the item
    // detail box beside it stays put
    // (docs/scorecard-unverified-rows-implement-084c-w540-20261225.json).
    let purse = if matches!(screen.focus, ShopFocus::Confirm) {
        Visibility::Hidden
    } else {
        Visibility::Inherited
    };
    for mut visibility in &mut gil_box {
        visibility.set_if_neq(purse);
    }

    let sizing = display(screen.quantity.is_some());
    for mut node in &mut quantity_box {
        if node.display != sizing {
            node.display = sizing;
        }
    }

    let rows = screen_rows(&screen, snap);
    let gil = current_gil(snap);
    let guild_sell = is_guild(snap) && screen.mode == ShopMode::Sell;
    let start = screen
        .viewport
        .start
        .min(rows.len().saturating_sub(screen.rows()));
    let focused = rows.get(screen.cursor).copied();
    // A list behind the quantity picker or the answers keeps its cursor
    // row's colour and loses the bar and the pointer.
    let list_focused = matches!(screen.focus, ShopFocus::List);
    // A guild stack list emptied by a sale keeps its cursor on the first,
    // blank row: the reference drew the bar and pointer there.
    let blank_cursor =
        rows.is_empty() && guild_sell && screen.guild_sell != GuildSellView::Merchandise;
    for (bar, mut visibility) in &mut bars {
        let on_cursor = start + bar.0 == screen.cursor
            && (screen.cursor < rows.len() || (blank_cursor && bar.0 == 0));
        let want = if list_focused && on_cursor {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *visibility != want {
            *visibility = want;
        }
    }

    let table = icon_cache.table(&dat_root);
    // The list shows the item's short name, such as "Eye Drops".
    let row_name = |row: &ShopRow| match row.item_no {
        INVENTORY_ROW_ITEM => INVENTORY_ROW_LABEL.to_string(),
        item_no => crate::hud::item_detail::list_name(table.as_deref(), item_no),
    };
    let enabled = |row: &ShopRow| match screen.mode {
        ShopMode::Buy => affordable(row, gil) && row.sellable && !rank_locked(row, snap),
        ShopMode::Sell => row.sellable,
    };
    // The inventory row has no item to describe; the reference leaves the
    // detail box empty there.
    let focused_item = focused
        .map(|r| r.item_no)
        .filter(|&item_no| item_no != INVENTORY_ROW_ITEM);
    let focused_slot = if screen.mode == ShopMode::Sell
        && !(guild_sell && screen.guild_sell == GuildSellView::Merchandise)
    {
        focused_item
            .and_then(|_| focused.map(|r| (ffxi_proto::map::container::LOC_INVENTORY, r.index)))
    } else {
        None
    };
    let (detail_name, detail_rows) = item_ui::focus_detail(
        focused_item,
        item_ui::ItemInstance::from_slot(focused_slot),
        snap,
        &dat_root,
        &mut icon_cache,
    );
    let badge_input = item_ui::with_slot(
        item_ui::badge_input(focused_item, &dat_root, &mut icon_cache),
        focused_slot,
        snap,
    );
    for mut badges in &mut badges_q {
        if badges.input != badge_input {
            badges.input = badge_input;
        }
    }

    // A sale and a guild purchase turn the picked name orange while it is counted or confirmed.
    // A purchase from a shopkeeper leaves it white.
    let picked_row = (matches!(screen.focus, ShopFocus::Quantity | ShopFocus::Confirm)
        && (screen.mode == ShopMode::Sell || is_guild(snap)))
    .then_some(screen.cursor);
    for (tag, mut text, mut ti, mut color, background) in text_q.iter_mut() {
        let (want, want_color) = match tag.0 {
            ShopTextRole::RowName(i) => match rows.get(start + i) {
                Some(row) => (
                    row_name(row),
                    name_color(enabled(row), picked_row == Some(start + i)),
                ),
                None => (String::new(), theme::TEXT),
            },
            ShopTextRole::RowPrice(i) => match rows.get(start + i) {
                Some(row) => (row_price(row, &screen, guild_sell), row_color(enabled(row))),
                None => (String::new(), theme::TEXT),
            },
            // On a selected locked row the rank word stays dim (reference
            // Cletae r3 Buffalo Hide).
            ShopTextRole::RowRank(i) => match rows.get(start + i) {
                Some(row) => (
                    row.guild_rank
                        .and_then(|req| guild_rank_word(req.rank))
                        .unwrap_or_default()
                        .to_string(),
                    row_color(enabled(row)),
                ),
                None => (String::new(), theme::TEXT),
            },
            ShopTextRole::Count(part) => {
                let (label, tint, bg) = stack_count::part_style(screen.quantity.as_ref(), part);
                if let Some(mut background) = background {
                    background.0 = bg;
                }
                (label, tint)
            }
            ShopTextRole::DetailName => match focused_item {
                Some(_) => (detail_name.clone(), theme::LIST_TEXT),
                // The inventory row and an emptied guild inventory list leave
                // the box blank on the reference.
                None if guild_sell => (String::new(), theme::MUTED),
                None => (empty_list_prompt(screen.mode).to_string(), theme::MUTED),
            },
            ShopTextRole::DetailBody => {
                let body = detail_rows
                    .iter()
                    .take(DETAIL_LINES)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join("\n");
                (body, theme::LIST_TEXT)
            }
        };
        write_game_text(&mut text, ti.as_mut(), want);
        if color.0 != want_color {
            color.0 = want_color;
        }
    }

    for (icon, mut node, mut image) in icon_q.iter_mut() {
        let handle = rows
            .get(start + icon.0)
            .filter(|r| r.item_no != INVENTORY_ROW_ITEM)
            .and_then(|r| icon_cache.ensure(r.item_no, &dat_root, &mut images));
        list_view::set_slot_icon(&mut node, &mut image, handle);
    }
    if let Ok(mut image) = detail_icon_q.single_mut() {
        let handle =
            focused_item.and_then(|item_no| icon_cache.ensure(item_no, &dat_root, &mut images));
        set_icon(&mut image, handle);
    }
}

/// Hides the detail plate while the focused row has no item, as the reference
/// leaves that box blank.
fn show_detail_plate(
    state: Res<SceneState>,
    screen: Res<ShopScreenState>,
    mut plates: Query<&mut Node, With<ShopDetailPlate>>,
) {
    let described = screen_rows(&screen, &state.snapshot)
        .get(screen.cursor)
        .is_some_and(|row| row.item_no != INVENTORY_ROW_ITEM);
    let display = if described {
        Display::Flex
    } else {
        Display::None
    };
    for mut node in &mut plates {
        if node.display != display {
            node.display = display;
        }
    }
}

/// Shows the guild rank column, and widens the list by it, only while a row of
/// the list names a rank.
fn size_shop_list(
    state: Res<SceneState>,
    screen: Res<ShopScreenState>,
    mut list_box: Query<&mut Node, With<ShopListBox>>,
    mut columns: Query<&mut Node, (With<ShopRankColumn>, Without<ShopListBox>)>,
) {
    let ranked = screen_rows(&screen, &state.snapshot).iter().any(|row| {
        row.guild_rank
            .and_then(|req| guild_rank_word(req.rank))
            .is_some()
    });
    let width = if ranked {
        PLAIN_LIST_WIDTH
            .plus(style::Length::points(RANK_COLUMN_PX))
            .val()
    } else {
        PLAIN_LIST_WIDTH.val()
    };
    for mut node in &mut list_box {
        if node.width != width {
            node.width = width;
        }
    }
    let display = if ranked { Display::Flex } else { Display::None };
    for mut node in &mut columns {
        if node.display != display {
            node.display = display;
        }
    }
}

/// Ordering label for the shop window's presentation and pointer systems.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ShopPresentationSet;

/// Owns the NPC shop window: its entities, its drawing, and the pointer
/// intents on its rows ([`ShopRowActivated`]).
///
/// The input owner submits every shop command and resets the screen state.
/// [`ShopScreenState`] and its appraisals stay with the HUD's shared state,
/// because that input owner asks for a quote only when no appraisal is known.
pub struct ShopPresentationPlugin {
    spawn_schedule: bevy::ecs::schedule::InternedScheduleLabel,
}

impl ShopPresentationPlugin {
    /// `schedule` spawns the window; the host despawns `InGameEntity` roots.
    pub fn new(schedule: impl bevy::ecs::schedule::ScheduleLabel) -> Self {
        Self {
            spawn_schedule: schedule.intern(),
        }
    }
}

impl Plugin for ShopPresentationPlugin {
    fn build(&self, app: &mut App) {
        add_tinted_text(app);
        crate::hud::item_screen::add_detail_icon_plates(app);
        app.init_resource::<ShopScreenState>()
            .init_resource::<ItemDatRoot>()
            .init_resource::<ItemIconCache>()
            .init_resource::<TargetMarksHidden>()
            .add_message::<ShopRowActivated>()
            .configure_sets(
                Update,
                ShopPresentationSet
                    .after(record_shop_appraisals)
                    .before(crate::hud::menu_list::MenuListSet),
            )
            .add_systems(self.spawn_schedule, spawn_shop_panel)
            .add_systems(
                Update,
                (
                    hide_target_marks_over_lists,
                    follow_shop_budget,
                    update_shop_panel_system,
                    size_shop_list,
                    show_detail_plate,
                    update_shop_scrollbar,
                    shop_mouse_hover_system,
                    shop_mouse_click_system,
                    shop_wheel_scroll_system,
                )
                    .chain()
                    .in_set(ShopPresentationSet),
            );
    }
}

/// Whether the window is on screen and answering.
fn shop_open(state: &SceneState, screen: &ShopScreenState) -> bool {
    state.snapshot.shop.is_some() && !screen.dismissed
}

/// The Target window and target cursor stay up beside the Buy/Sell picker and go in its lists.
fn hide_target_marks_over_lists(
    state: Res<SceneState>,
    screen: Res<ShopScreenState>,
    mut hidden: ResMut<TargetMarksHidden>,
) {
    let over_list = shop_open(&state, &screen) && screen.focus != ShopFocus::Menu;
    hidden.set_if_neq(TargetMarksHidden(over_list));
}

/// The ware list's scrollbar, in its own system so its `&mut Node` queries stay
/// disjoint from the panel's.
pub(crate) fn update_shop_scrollbar(
    state: Res<SceneState>,
    screen: Res<ShopScreenState>,
    mut track_q: Query<&mut Node, (With<ShopScrollTrack>, Without<ShopScrollThumb>)>,
    mut thumb_q: Query<&mut Node, (With<ShopScrollThumb>, Without<ShopScrollTrack>)>,
) {
    if !shop_open(&state, &screen) {
        return;
    }
    let total = screen_rows(&screen, &state.snapshot).len();
    if let (Ok(mut track), Ok(mut thumb)) = (track_q.single_mut(), thumb_q.single_mut()) {
        let start = screen.viewport.start;
        list_view::apply_scrollbar_page(&mut track, &mut thumb, start, total, screen.rows());
    }
}

/// Takes the page from the window's row budget and keeps the cursor row on it.
fn follow_shop_budget(
    state: Res<SceneState>,
    mut screen: ResMut<ShopScreenState>,
    budgets: Query<&RowBudget, With<ShopPanel>>,
) {
    let Ok(budget) = budgets.single() else {
        return;
    };
    let rows = budget.visible();
    let len = screen_rows(&screen, &state.snapshot).len();
    let mut viewport = screen.viewport;
    viewport.follow_rows(screen.cursor, len, rows);
    if screen.page_rows != Some(rows) || screen.viewport != viewport {
        screen.page_rows = Some(rows);
        screen.viewport = viewport;
    }
}

/// Keep every quote the server sends while the list is up, so each row can go on
/// showing its price the way the reference does (unverified lead).
pub(crate) fn record_shop_appraisals(state: Res<SceneState>, mut screen: ResMut<ShopScreenState>) {
    if screen.mode == ShopMode::Sell {
        let rows = screen_rows(&screen, &state.snapshot);
        screen.retain_appraisals(&rows);
    }
    let Some(sale) = state
        .snapshot
        .shop
        .as_ref()
        .and_then(|shop| shop.pending_sale.as_ref())
    else {
        return;
    };
    let known = screen.appraised.iter().any(|a| {
        (a.item_index, a.item_no, a.unit_price) == (sale.item_index, sale.item_no, sale.unit_price)
    });
    if !known {
        screen.record_appraisal(sale);
    }
}

/// Hovering moves the cursor onto the row under the pointer, so a click lands
/// where it looks like it will. Only the region that already owns focus answers:
/// the pointer must not reach past a step that is waiting for an answer.
pub(crate) fn shop_mouse_hover_system(
    state: Res<SceneState>,
    mut screen: ResMut<ShopScreenState>,
    mut hover: ListHover,
    hot: Query<(Entity, &Hovered, &ShopHotRow)>,
) {
    let pointed = hover.take(hot.iter().map(|(row, hovered, _)| (row, hovered.0)));
    if !shop_open(&state, &screen) {
        return;
    }
    let len = screen_rows(&screen, &state.snapshot).len();
    let start = screen.viewport.start;
    if let Some((_, _, row)) = pointed.and_then(|row| hot.get(row).ok()) {
        match (row.region, screen.focus) {
            (ShopRegion::Menu, ShopFocus::Menu) => {
                screen.menu_cursor = row.slot.min(ShopMode::ROWS.len() - 1);
            }
            (ShopRegion::List, ShopFocus::List) => {
                let index = start + row.slot;
                if index < len {
                    screen.set_cursor(index, len);
                }
            }
            (ShopRegion::Confirm, ShopFocus::Confirm) => {
                screen.confirm_yes = row.slot == CONFIRM_YES_SLOT;
            }
            _ => {}
        }
    }
}

pub(crate) fn shop_mouse_click_system(
    state: Res<SceneState>,
    screen: Res<ShopScreenState>,
    hot: Query<&ShopHotRow>,
    mut out: MessageWriter<ShopRowActivated>,
    mut presses: MessageReader<PointerPress>,
    parents: Query<&ChildOf>,
) {
    let pressed_rows = super::primary_pressed_rows(&mut presses, &hot, &parents);
    if !shop_open(&state, &screen) {
        return;
    }
    for row in pressed_rows {
        {
            out.write(ShopRowActivated {
                region: row.region,
                slot: row.slot,
            });
        }
    }
}

/// The wheel walks the ware list under the pointer a row at a time. It moves the
/// cursor rather than the page on its own: the page follows the cursor every
/// frame, so a page scrolled away from it would snap straight back. Wheel away
/// from the player walks toward the top of the list, where the row index is
/// lowest.
pub(crate) fn shop_wheel_scroll_system(
    mut wheel: MessageReader<MouseWheel>,
    state: Res<SceneState>,
    mut screen: ResMut<ShopScreenState>,
    list_q: Query<&RelativeCursorPosition, With<ShopListBox>>,
    mut accum: Local<f32>,
) {
    let delta: f32 = wheel.read().map(|ev| ev.y).sum();
    if delta == 0.0 || !shop_open(&state, &screen) {
        return;
    }
    if !matches!(screen.focus, ShopFocus::List) {
        return;
    }
    if !list_q.iter().any(|rel| rel.cursor_over()) {
        return;
    }
    let len = screen_rows(&screen, &state.snapshot).len();
    let (cursor, frac) = list_view::apply_wheel_delta(screen.cursor, *accum, -delta, len);
    *accum = frac;
    screen.set_cursor(cursor, len);
}

/// The per-unit price the server quoted for the focused sell row, once its
/// appraisal has come back. `None` on the buy side (the list already prices
/// every row) and while a sell quote is still in flight.
pub fn sell_unit_price(screen: &ShopScreenState, row: Option<&ShopRow>) -> Option<u32> {
    if screen.mode != ShopMode::Sell {
        return None;
    }
    screen.appraised_price(row?)
}

fn empty_list_prompt(mode: ShopMode) -> &'static str {
    match mode {
        ShopMode::Buy => "Nothing for sale.",
        ShopMode::Sell => "Nothing you can sell.",
    }
}

/// The most of a buy row that one purchase can take: the item's stack size,
/// or fewer when the purse does not cover a full stack. The reference offered
/// 12 Antidotes at 328 gil with 5,000 gil, and 66 of a 75 gil item.
pub fn buy_limit(row: &ShopRow, gil: u32) -> u32 {
    let stack = ffxi_vocab::item_flags::stack_size(row.item_no) as u32;
    let affordable = gil.checked_div(row.price).unwrap_or(stack);
    stack.min(affordable).max(1)
}

/// A sell row starts blank — the server only reveals a price in the 0x03D
/// appraisal a confirm asks for (vendor/server/src/map/packets/s2c/0x03d_shop_sell.cpp) —
/// and keeps the quote once it lands. A guild's sell list carries its prices;
/// the reference showed them on the guild's list and on the filtered
/// inventory, and none on the whole inventory or the inventory row.
fn row_price(row: &ShopRow, screen: &ShopScreenState, guild_sell: bool) -> String {
    match screen.mode {
        ShopMode::Buy => format!("{} G", group_digits(row.price)),
        ShopMode::Sell if guild_sell => {
            if row.item_no == INVENTORY_ROW_ITEM || row.price == 0 {
                String::new()
            } else {
                format!("{} G", group_digits(row.price))
            }
        }
        ShopMode::Sell => screen
            .appraised_price(row)
            .map(|unit| format!("{} G", group_digits(unit)))
            .unwrap_or_default(),
    }
}

fn affordable(row: &ShopRow, gil: u32) -> bool {
    row.price <= gil
}

#[cfg(test)]
mod plugin_tests {
    use super::*;
    use kuluu_render_ui::input_mode::InputMode;
    use kuluu_snapshot::ShopState;

    #[derive(bevy::ecs::schedule::ScheduleLabel, Debug, Clone, PartialEq, Eq, Hash)]
    struct EnterGame;

    /// The plugin spawns one hidden window on the host schedule, shows it
    /// while a shop side is open, and hides it once the input owner
    /// dismisses it.
    #[test]
    fn the_plugin_owns_one_window_that_follows_the_open_shop() {
        let mut app = App::new();
        app.add_plugins(bevy::asset::AssetPlugin::default());
        app.init_asset::<Image>();
        app.add_message::<PointerPress>()
            .add_message::<MouseWheel>()
            .init_resource::<SceneState>()
            .insert_resource(InputMode::World);
        app.init_schedule(EnterGame);
        app.add_plugins(ShopPresentationPlugin::new(EnterGame));
        let displays = |app: &mut App| {
            let world = app.world_mut();
            let mut q = world.query_filtered::<&Node, With<ShopPanel>>();
            q.iter(world).map(|node| node.display).collect::<Vec<_>>()
        };

        app.update();
        assert!(displays(&mut app).is_empty());
        app.world_mut().run_schedule(EnterGame);
        app.update();
        assert_eq!(displays(&mut app), [Display::None]);

        app.world_mut().resource_mut::<SceneState>().snapshot.shop = Some(ShopState {
            opened: true,
            ..Default::default()
        });
        // The picker stands alone; the window opens once a side is chosen.
        app.insert_resource(ShopScreenState {
            focus: ShopFocus::List,
            ..ShopScreenState::opened()
        });
        app.update();
        assert_eq!(displays(&mut app), [Display::Flex]);

        app.world_mut().resource_mut::<ShopScreenState>().dismiss();
        app.update();
        assert_eq!(displays(&mut app), [Display::None]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_snapshot::{ContainerView, InventoryItem, ShopSale, ShopState};

    fn shop_with(items: &[(u8, u16, u32)]) -> ShopState {
        ShopState {
            items: items
                .iter()
                .map(|&(shop_index, item_no, price)| ShopItem {
                    price,
                    item_no,
                    shop_index,
                    skill: 0,
                    guild_info: 0,
                })
                .collect(),
            opened: true,
            ..Default::default()
        }
    }

    #[test]
    fn the_lists_hide_the_target_marks_and_the_picker_shows_them() {
        let mut app = App::new();
        app.init_resource::<SceneState>()
            .init_resource::<TargetMarksHidden>()
            .insert_resource(ShopScreenState::opened())
            .add_systems(Update, hide_target_marks_over_lists);
        app.world_mut().resource_mut::<SceneState>().snapshot.shop = Some(shop_with(&[(0, 1, 1)]));
        for (focus, hidden) in [
            (ShopFocus::Menu, false),
            (ShopFocus::List, true),
            (ShopFocus::Quantity, true),
        ] {
            app.world_mut().resource_mut::<ShopScreenState>().focus = focus;
            app.update();
            assert_eq!(app.world().resource::<TargetMarksHidden>().0, hidden);
        }
        app.world_mut().resource_mut::<ShopScreenState>().dismiss();
        app.update();
        assert!(!app.world().resource::<TargetMarksHidden>().0);
    }

    fn inv_item(index: u8, item_no: u16, quantity: u32, locked: bool) -> InventoryItem {
        InventoryItem {
            container: ffxi_proto::map::container::LOC_INVENTORY,
            index,
            item_no,
            quantity,
            locked,
            unselectable: false,
            lock_flg: 0,
            charges_remaining: None,
            next_use_vana_ts: None,
            use_delay_end_vana_ts: None,
            ready: None,
            bazaar_price: 0,
        }
    }

    /// A shop window with the list open over `snapshot`, driven by the plugin.
    fn listing_app(snapshot: SceneSnapshot) -> App {
        let mut app = App::new();
        app.add_plugins(bevy::asset::AssetPlugin::default());
        app.init_asset::<Image>();
        app.add_message::<PointerPress>()
            .add_message::<MouseWheel>()
            .insert_resource(kuluu_render_ui::input_mode::InputMode::World)
            .insert_resource(SceneState {
                snapshot,
                ..Default::default()
            })
            .insert_resource(ShopScreenState {
                focus: ShopFocus::List,
                ..ShopScreenState::opened()
            })
            .add_plugins(ShopPresentationPlugin::new(Startup));
        app.update();
        app
    }

    /// The list frame's width and the display of each row's rank column.
    fn list_shape(app: &mut App) -> (Val, Vec<Display>) {
        let world = app.world_mut();
        let width = world
            .query_filtered::<&Node, With<ShopListBox>>()
            .single(world)
            .unwrap()
            .width;
        let columns: Vec<Entity> = world
            .query::<(&ShopText, &ChildOf)>()
            .iter(world)
            .filter(|(tag, _)| matches!(tag.0, ShopTextRole::RowRank(_)))
            .map(|(_, of)| of.parent())
            .collect();
        let shown = columns
            .into_iter()
            .map(|column| world.get::<Node>(column).unwrap().display)
            .collect();
        (width, shown)
    }

    /// The reference list is 274 wide on a shop with no guild rank and 382 wide where it names
    /// ranks.
    #[test]
    fn the_list_takes_the_rank_column_only_where_a_row_names_a_rank() {
        let mut plain = listing_app(SceneSnapshot {
            shop: Some(shop_with(&[(0, 4148, 328)])),
            ..Default::default()
        });
        let (width, columns) = list_shape(&mut plain);
        assert_eq!(width, pt(274.5));
        assert_eq!(columns, [Display::None; LIST_ROWS]);

        let mut shop = shop_with(&[(0, 4148, 328)]);
        shop.items[0].skill = 53;
        shop.items[0].guild_info = 200;
        let mut ranked = listing_app(SceneSnapshot {
            shop: Some(shop),
            ..Default::default()
        });
        let (width, columns) = list_shape(&mut ranked);
        assert_eq!(width, pt(382.5));
        assert_eq!(columns, [Display::Flex; LIST_ROWS]);
    }

    /// The reference shop card stands the icon on a grey plate and draws the name
    /// white.
    #[test]
    fn the_detail_icon_stands_on_a_plate_under_a_white_name() {
        let mut app = listing_app(SceneSnapshot {
            shop: Some(shop_with(&[(0, 4148, 328)])),
            ..Default::default()
        });
        let world = app.world_mut();
        let plate = world
            .query_filtered::<&ChildOf, With<ShopDetailIcon>>()
            .single(world)
            .unwrap()
            .parent();
        assert!(world.get::<list_view::ListSlot>(plate).is_some());
        let name = world
            .query::<(&ShopText, &TextColor)>()
            .iter(world)
            .find(|(tag, _)| matches!(tag.0, ShopTextRole::DetailName))
            .map(|(_, color)| color.0);
        assert_eq!(name, Some(theme::LIST_TEXT));
    }

    /// The shop describes its focused ware on the shared item card: the plate, a white
    /// name and proportional text.
    #[test]
    fn the_shop_card_is_the_item_description_card() {
        use crate::hud::item_screen::card_checks;
        let mut app = listing_app(SceneSnapshot {
            shop: Some(shop_with(&[(0, 4148, 328)])),
            ..Default::default()
        });
        let world = app.world_mut();
        let texts: Vec<Entity> = world
            .query::<(Entity, &ShopText)>()
            .iter(world)
            .filter(|(_, tag)| matches!(tag.0, ShopTextRole::DetailName | ShopTextRole::DetailBody))
            .map(|(entity, _)| entity)
            .collect();
        assert_eq!(texts.len(), 2);
        for text in texts {
            card_checks::assert_card_text(world, text);
        }
        let icon = world
            .query_filtered::<Entity, With<ShopDetailIcon>>()
            .single(world)
            .unwrap();
        card_checks::assert_card_plate(world, icon);
        let badges = world
            .query_filtered::<Entity, With<ShopDetailBadges>>()
            .single(world)
            .unwrap();
        let frame = card_checks::card_of(world, badges);
        card_checks::assert_card_insets(world, frame);
    }

    /// The reference draws small slanted prices.
    #[test]
    fn buy_prices_draw_slanted_at_the_value_size() {
        let mut app = listing_app(SceneSnapshot {
            shop: Some(shop_with(&[(0, 4148, 328)])),
            ..Default::default()
        });
        let mut prices = app.world_mut().query::<(
            &ShopText,
            &TextFont,
            Has<crate::hud::typography::CatalogueItalic>,
            Has<crate::hud::typography::ProportionalFace>,
        )>();
        let size = style::text_font(style::text_size::VALUE).font_size;
        let mut seen = 0;
        for (tag, font, slanted, proportional) in prices.iter(app.world()) {
            if matches!(tag.0, ShopTextRole::RowPrice(_)) {
                seen += 1;
                assert_eq!(font.font_size, size);
                assert!(slanted);
                assert!(!proportional);
            }
        }
        assert_eq!(seen, LIST_ROWS);
    }

    #[test]
    fn the_answers_draw_as_a_menu_list_with_the_pointer_on_the_selected_one() {
        let mut app = App::new();
        app.init_resource::<Assets<Image>>()
            .init_resource::<ItemDatRoot>()
            .init_resource::<ItemIconCache>()
            .insert_resource(SceneState {
                snapshot: SceneSnapshot {
                    shop: Some(shop_with(&[])),
                    ..Default::default()
                },
                ..Default::default()
            })
            .insert_resource(ShopScreenState {
                focus: ShopFocus::Confirm,
                ..Default::default()
            })
            .add_systems(Startup, spawn_shop_panel)
            .add_systems(
                Update,
                update_shop_panel_system.before(menu_list::MenuListSet),
            );
        menu_list::probe::add_draw(&mut app);
        for (mode, action) in [(ShopMode::Buy, "Buy"), (ShopMode::Sell, "Sell")] {
            for selected in [true, false] {
                let mut screen = app.world_mut().resource_mut::<ShopScreenState>();
                screen.mode = mode;
                screen.confirm_yes = selected;
                app.update();
                let mut lists = app.world_mut().query::<(Entity, &ShopList, &Node)>();
                let (mut answers, mut picker_shown) = (None, false);
                for (entity, list, node) in lists.iter(app.world()) {
                    match list.0 {
                        ShopRegion::Confirm => answers = Some(entity),
                        _ => picker_shown = node.display != Display::None,
                    }
                }
                assert!(!picker_shown, "the picker is not drawn behind the answers");
                let shown = menu_list::probe::shown(app.world(), answers.expect("answers"));
                let cursor = if selected { 0 } else { 1 };
                assert_eq!(
                    shown
                        .iter()
                        .map(|row| row.label.as_str())
                        .collect::<Vec<_>>(),
                    [action, "Cancel"]
                );
                for row in &shown {
                    assert_eq!(row.pointer, row.slot == cursor);
                    assert_eq!(row.color != theme::PILL_TEXT, row.slot == cursor);
                }
            }
        }
    }

    #[test]
    fn the_answers_hide_the_purse_without_giving_up_its_space() {
        let mut app = App::new();
        app.init_resource::<Assets<Image>>()
            .init_resource::<ItemDatRoot>()
            .init_resource::<ItemIconCache>()
            .insert_resource(SceneState {
                snapshot: SceneSnapshot {
                    shop: Some(shop_with(&[(0, 4096, 100)])),
                    ..Default::default()
                },
                ..Default::default()
            })
            .insert_resource(ShopScreenState {
                focus: ShopFocus::Confirm,
                ..Default::default()
            })
            .add_systems(Startup, spawn_shop_panel)
            .add_systems(Update, update_shop_panel_system);
        let purse = |app: &mut App| {
            let mut boxes = app
                .world_mut()
                .query_filtered::<(&Node, &Visibility), With<ShopGilBox>>();
            let (node, visibility) = boxes.single(app.world()).expect("one gil box");
            (node.display, *visibility)
        };
        app.update();
        assert_eq!(purse(&mut app), (Display::Flex, Visibility::Hidden));
        app.world_mut().resource_mut::<ShopScreenState>().focus = ShopFocus::List;
        app.update();
        assert_eq!(purse(&mut app), (Display::Flex, Visibility::Inherited));
    }

    #[test]
    fn buy_rows_come_from_the_shop_stock() {
        let snap = SceneSnapshot {
            shop: Some(shop_with(&[(0, 4096, 100), (1, 4097, 250)])),
            ..Default::default()
        };
        let rows = rows_for(ShopMode::Buy, &snap);
        assert_eq!(rows.len(), 2);
        assert_eq!(
            (rows[1].index, rows[1].item_no, rows[1].price),
            (1, 4097, 250)
        );
        assert_eq!(rows[0].quantity, 0, "shop stock is unlimited");
    }

    #[test]
    fn guild_rank_words_start_at_recruit_and_skip_amateur() {
        assert_eq!(guild_rank_word(0), None, "Amateur draws no word");
        assert_eq!(guild_rank_word(1), Some("Recruit"));
        assert_eq!(guild_rank_word(2), Some("Initiate"));
        assert_eq!(guild_rank_word(3), Some("Novice"));
        assert_eq!(guild_rank_word(4), Some("Apprentice"));
        assert_eq!(guild_rank_word(5), Some("Journeyman"));
        assert_eq!(guild_rank_word(6), Some("Craftsman"));
        assert_eq!(guild_rank_word(7), Some("Artisan"));
        assert_eq!(guild_rank_word(15), Some("Legend"));
        assert_eq!(guild_rank_word(16), None, "beyond the craft rank table");
    }

    #[test]
    fn a_buy_row_reads_its_craft_and_rank_from_skill_and_guild_info() {
        assert_eq!(
            guild_rank_of(53, 100),
            Some(GuildRank { craft: 53, rank: 0 })
        );
        assert_eq!(
            guild_rank_of(53, 200),
            Some(GuildRank { craft: 53, rank: 1 })
        );
        assert_eq!(
            guild_rank_of(50, 500),
            Some(GuildRank { craft: 50, rank: 4 })
        );
        assert_eq!(guild_rank_of(0, 100), None, "no craft");
        assert_eq!(guild_rank_of(53, 0), None, "no guild info");
        assert_eq!(
            guild_rank_of(64, 200),
            None,
            "Skill >= 64 is a job restriction"
        );
        let snap = SceneSnapshot {
            shop: Some(ShopState {
                items: vec![ShopItem {
                    price: 600,
                    item_no: 852,
                    shop_index: 3,
                    skill: 53,
                    guild_info: 200,
                }],
                opened: true,
                ..Default::default()
            }),
            ..Default::default()
        };
        let rows = rows_for(ShopMode::Buy, &snap);
        assert_eq!(rows[0].guild_rank, Some(GuildRank { craft: 53, rank: 1 }));
    }

    #[test]
    fn a_row_locks_above_the_players_rank_in_the_craft_its_skill_names() {
        let row = |craft, rank| ShopRow {
            index: 0,
            item_no: 852,
            price: 600,
            quantity: 0,
            sellable: true,
            guild_rank: Some(GuildRank { craft, rank }),
        };
        let snap_with = |leathercraft: u16, smithing: u16| {
            let mut skill_base = vec![0u16; 64];
            skill_base[53] = leathercraft;
            skill_base[50] = smithing;
            SceneSnapshot {
                skill_base,
                ..Default::default()
            }
        };
        let amateur = row(53, 0);
        let recruit = row(53, 1);
        let novice = row(53, 3);
        let no_rank = snap_with(0, 0);
        assert!(!rank_locked(&amateur, &no_rank), "Amateur never locks");
        assert!(rank_locked(&recruit, &no_rank));
        assert!(rank_locked(&novice, &no_rank));
        let rank_one = snap_with(1, 0);
        assert!(
            !rank_locked(&recruit, &rank_one),
            "a held rank is not locked"
        );
        assert_eq!(
            guild_rank_word(1),
            Some("Recruit"),
            "a held rank still draws its word"
        );
        assert!(rank_locked(&novice, &rank_one));
        let rank_three = snap_with(3, 0);
        assert!(!rank_locked(&novice, &rank_three));
        let levelled = snap_with(0x8320, 0);
        assert!(
            rank_locked(&recruit, &levelled),
            "skill level 25 with rank 0 stays Amateur"
        );
        let smith_five = snap_with(0, 5);
        assert!(
            rank_locked(&recruit, &smith_five),
            "the row's Skill picks the craft"
        );
        assert!(!rank_locked(&row(50, 5), &smith_five));
        assert!(
            rank_locked(&recruit, &SceneSnapshot::default()),
            "a missing 0x062 table reads as Amateur"
        );
        assert!(!rank_locked(
            &ShopRow {
                index: 0,
                item_no: 4096,
                price: 100,
                quantity: 0,
                sellable: true,
                guild_rank: None,
            },
            &no_rank
        ));
    }

    #[test]
    fn sell_rows_list_locked_and_nosale_items_as_not_taken() {
        // item 7 (gold_bed) carries @FLAG_NOSALE in item_basic.sql; item 2
        // (simple_bed) does not.
        let snap = SceneSnapshot {
            shop: Some(shop_with(&[])),
            containers: vec![ContainerView {
                id: ffxi_proto::map::container::LOC_INVENTORY,
                capacity: 30,
                items: vec![
                    inv_item(0, ffxi_proto::map::GIL_ITEM_NO, 5000, false),
                    inv_item(1, 2, 1, false),
                    inv_item(2, 7, 1, false),
                    inv_item(3, 2, 3, true),
                ],
            }],
            ..Default::default()
        };
        let rows = rows_for(ShopMode::Sell, &snap);
        assert_eq!(
            rows.iter()
                .map(|r| (r.index, r.sellable))
                .collect::<Vec<_>>(),
            [(1, true), (2, false), (3, false)],
            "gil is not listed; NoSale and locked slots are listed and not taken"
        );
    }

    #[test]
    fn cancel_unwinds_one_level_at_a_time() {
        let mut s = ShopScreenState::opened();
        assert_eq!(s.focus, ShopFocus::Menu, "the Buy/Sell picker opens first");
        s.enter_list();
        assert_eq!(s.focus, ShopFocus::List);
        assert_eq!(s.mode, ShopMode::Buy);
    }

    #[test]
    fn picker_cursor_selects_the_sell_side() {
        let mut s = ShopScreenState::opened();
        s.move_menu_cursor(1);
        assert_eq!(s.menu_mode(), ShopMode::Sell);
        s.move_menu_cursor(1);
        assert_eq!(s.menu_mode(), ShopMode::Buy, "the picker wraps");
        s.move_menu_cursor(-1);
        assert_eq!(s.menu_mode(), ShopMode::Sell);
        s.enter_list();
        assert_eq!(s.mode, ShopMode::Sell);
    }

    #[test]
    fn the_picker_reopens_on_the_last_side_entered() {
        let mut s = ShopScreenState::opened();
        s.move_menu_cursor(1);
        s.enter_list();
        s.reset();
        assert_eq!(s.focus, ShopFocus::Menu);
        assert_eq!(s.menu_cursor, 1);
        assert_eq!(s.menu_mode(), ShopMode::Sell);
        s.dismiss();
        assert_eq!(s.menu_mode(), ShopMode::Sell, "dismiss keeps the side");
        s.reset_session();
        assert_eq!(s.menu_mode(), ShopMode::Buy, "a new session opens on Buy");
    }

    #[test]
    fn a_quote_goes_when_the_last_stack_of_its_item_is_gone() {
        let crystals = ShopRow {
            index: 8,
            item_no: 4096,
            price: 0,
            quantity: 12,
            sellable: true,
            guild_rank: None,
        };
        let ore = ShopRow {
            index: 9,
            item_no: 640,
            price: 0,
            quantity: 3,
            sellable: true,
            guild_rank: None,
        };
        let mut s = ShopScreenState::opened();
        s.mode = ShopMode::Sell;
        s.record_appraisal(&ShopSale {
            item_index: crystals.index,
            item_no: crystals.item_no,
            unit_price: 1_250,
            count: 1,
        });
        s.record_appraisal(&ShopSale {
            item_index: ore.index,
            item_no: ore.item_no,
            unit_price: 40,
            count: 1,
        });
        s.retain_appraisals(&[crystals, ore]);
        assert_eq!(s.appraised.len(), 2);
        s.retain_appraisals(&[crystals]);
        assert_eq!(s.appraised.len(), 1);
        assert_eq!(row_price(&crystals, &s, false), "1,250 G");
        assert_eq!(row_price(&ore, &s, false), "");
    }

    #[test]
    fn staging_a_buy_prices_it_and_moves_to_the_confirm_step() {
        let mut s = ShopScreenState {
            focus: ShopFocus::Quantity,
            quantity: Some(StackCount::new(12)),
            ..Default::default()
        };
        let row = ShopRow {
            index: 3,
            item_no: 4096,
            price: 250,
            quantity: 0,
            sellable: true,
            guild_rank: None,
        };
        let buy = s.stage_buy(&row, 4);
        assert_eq!((buy.shop_index, buy.quantity, buy.total_gil), (3, 4, 1000));
        assert!(s.quantity.is_none(), "the picker closes behind the prompt");
        assert_eq!(s.focus, ShopFocus::Confirm);
    }

    /// The observed reference sequence, 0-based (cursor/page start):
    /// 10/1 -> 20/11 -> 30/21 -> 40/31 -> 50/41 -> 58/49 (clamped) -> Left -> 48/39
    /// (docs/items-window-observations.md).
    #[test]
    fn left_right_page_the_list_the_way_retail_does() {
        const LEN: usize = 59;
        let mut s = ShopScreenState {
            focus: ShopFocus::List,
            cursor: 10,
            viewport: ListViewport { start: 1 },
            ..Default::default()
        };
        for expected in [(20, 11), (30, 21), (40, 31), (50, 41), (58, 49)] {
            s.page(1, LEN);
            assert_eq!((s.cursor, s.viewport.start), expected);
        }
        s.page(1, LEN);
        assert_eq!(
            (s.cursor, s.viewport.start),
            (58, 49),
            "both ends clamp instead of wrapping"
        );
        s.page(-1, LEN);
        assert_eq!((s.cursor, s.viewport.start), (48, 39));
    }

    #[test]
    fn up_down_clamp_and_scroll_the_page_one_row() {
        const LEN: usize = 30;
        let mut s = ShopScreenState {
            focus: ShopFocus::List,
            ..Default::default()
        };
        s.move_cursor(-1, LEN);
        assert_eq!((s.cursor, s.viewport.start), (0, 0), "the top row holds");

        for _ in 0..LIST_ROWS {
            s.move_cursor(1, LEN);
        }
        assert_eq!(
            (s.cursor, s.viewport.start),
            (LIST_ROWS, 1),
            "leaving the page scrolls it by one row, cursor on the edge"
        );

        for _ in 0..LEN {
            s.move_cursor(1, LEN);
        }
        assert_eq!((s.cursor, s.viewport.start), (LEN - 1, LEN - LIST_ROWS));
    }

    #[test]
    fn a_short_list_never_scrolls() {
        let mut s = ShopScreenState {
            focus: ShopFocus::List,
            ..Default::default()
        };
        s.page(1, 4);
        assert_eq!((s.cursor, s.viewport.start), (3, 0));
    }

    /// A quote stays on its item's rows while the list is up.
    #[test]
    fn an_appraisal_stays_on_its_item_until_the_list_closes() {
        let crystals = ShopRow {
            index: 8,
            item_no: 4096,
            price: 0,
            quantity: 12,
            sellable: true,
            guild_rank: None,
        };
        let ore = ShopRow {
            index: 9,
            item_no: 640,
            price: 0,
            quantity: 3,
            sellable: true,
            guild_rank: None,
        };
        let mut s = ShopScreenState::opened();
        s.mode = ShopMode::Sell;
        assert_eq!(row_price(&crystals, &s, false), "");

        s.record_appraisal(&ShopSale {
            item_index: crystals.index,
            item_no: crystals.item_no,
            unit_price: 1_250,
            count: 1,
        });
        assert_eq!(row_price(&crystals, &s, false), "1,250 G");
        let second_stack = ShopRow {
            index: 11,
            ..crystals
        };
        assert_eq!(
            row_price(&second_stack, &s, false),
            "1,250 G",
            "one quote prices every stack of the item"
        );
        assert_eq!(row_price(&ore, &s, false), "", "another item is not priced");

        s.record_appraisal(&ShopSale {
            item_index: ore.index,
            item_no: ore.item_no,
            unit_price: 40,
            count: 1,
        });
        assert_eq!(
            row_price(&crystals, &s, false),
            "1,250 G",
            "a second quote does not displace the first"
        );
        assert_eq!(row_price(&ore, &s, false), "40 G");

        s.record_appraisal(&ShopSale {
            item_index: crystals.index,
            item_no: crystals.item_no,
            unit_price: 1_300,
            count: 12,
        });
        assert_eq!(s.appraised.len(), 2);
        assert_eq!(
            row_price(&crystals, &s, false),
            "1,300 G",
            "a new quote for the item replaces the earlier one"
        );

        s.move_menu_cursor(1);
        s.enter_list();
        assert_eq!(s.mode, ShopMode::Sell);
        assert_eq!(
            row_price(&crystals, &s, false),
            "",
            "quotes belong to the list that collected them"
        );
    }

    #[test]
    fn an_emptied_list_drops_the_cursor_back_to_the_picker() {
        let mut s = ShopScreenState {
            focus: ShopFocus::List,
            cursor: 3,
            ..Default::default()
        };
        s.clamp(0, false);
        assert_eq!(s.focus, ShopFocus::Menu);
        assert_eq!(s.cursor, 0);
    }

    #[test]
    fn opening_each_prompt_requires_a_new_transaction_selection() {
        for mode in [ShopMode::Buy, ShopMode::Sell] {
            let mut screen = ShopScreenState {
                mode,
                confirm_yes: true,
                ..Default::default()
            };
            screen.enter_confirm();
            assert!(!screen.confirm_yes);
            screen.confirm_yes = true;
            screen.enter_confirm();
            assert!(
                !screen.confirm_yes,
                "reopening clears the previous action selection"
            );
        }
    }

    #[test]
    fn the_help_bar_line_stays_behind_the_answers() {
        let snap = SceneSnapshot::default();
        let mut s = ShopScreenState::opened();
        s.enter_list();
        let listed = help_bar_content(&s, &snap);
        assert_eq!(listed, Some((SHOP_TITLE.into(), HELP_BUY.into())));
        s.focus = ShopFocus::Quantity;
        assert_eq!(help_bar_content(&s, &snap), listed);
        s.enter_confirm();
        assert_eq!(help_bar_content(&s, &snap), listed);
    }

    #[test]
    fn the_buy_sell_picker_draws_pills() {
        let picker = picker_list(&ShopScreenState::opened(), &SceneSnapshot::default())
            .expect("the picker has focus when the shop opens");
        assert_eq!(picker.rows.len(), ShopMode::ROWS.len());
        assert!(picker.rows.iter().all(|row| row.pill));
    }

    #[test]
    fn the_answers_ask_no_question() {
        let mut s = ShopScreenState::opened();
        assert_eq!(confirm_list(&s), None);
        s.enter_list();
        s.enter_confirm();
        let answers = confirm_list(&s).expect("the answers have focus");
        assert_eq!(answers.question, None);
        assert!(
            answers.rows.iter().all(|row| row.pill),
            "the answers are pills"
        );
        assert_eq!(
            answers.cursor,
            Some(CONFIRM_YES_SLOT + 1),
            "Cancel is the default"
        );
    }

    #[test]
    fn a_purchase_is_limited_by_the_stack_and_by_the_purse() {
        // Antidote: a stack of 12 at 328 gil.
        let antidote = ShopRow {
            index: 1,
            item_no: 4148,
            price: 328,
            quantity: 0,
            sellable: true,
            guild_rank: None,
        };
        assert_eq!(buy_limit(&antidote, 5_000), 12, "the stack size");
        assert_eq!(buy_limit(&antidote, 1_000), 3, "what the purse covers");
        assert_eq!(buy_limit(&antidote, 10), 1, "never below one");
    }

    #[test]
    fn the_picker_has_no_help_bar_and_each_list_names_its_side() {
        let snap = SceneSnapshot::default();
        let mut s = ShopScreenState::opened();
        assert_eq!(help_bar_content(&s, &snap), None);
        s.move_menu_cursor(1);
        assert_eq!(help_bar_content(&s, &snap), None);
        s.enter_list();
        assert_eq!(
            help_bar_content(&s, &snap),
            Some((SHOP_TITLE.into(), HELP_SELL.into()))
        );
    }

    #[test]
    fn the_picker_list_is_drawn_only_while_it_has_focus() {
        let mut s = ShopScreenState::opened();
        s.move_menu_cursor(1);
        let snap = SceneSnapshot {
            shop: Some(shop_with(&[(0, 4148, 328)])),
            ..Default::default()
        };
        let picker = picker_list(&s, &snap).expect("the picker has focus");
        assert_eq!(
            picker
                .rows
                .iter()
                .map(|row| row.label.as_str())
                .collect::<Vec<_>>(),
            ["Buy", "Sell"]
        );
        assert_eq!(picker.cursor, Some(1));
        assert!(picker.focused);
        assert!(picker.rows[0].enabled);
        assert!(!picker.rows[1].enabled, "nothing to sell");
        s.focus = ShopFocus::List;
        assert_eq!(picker_list(&s, &snap), None);
    }

    fn guild_snapshot(wares: &[(u16, u8, u32)]) -> SceneSnapshot {
        let mut shop = shop_with(&[]);
        shop.guild = Some(kuluu_snapshot::GuildShop {
            stock: wares
                .iter()
                .map(|&(item_no, count, price)| GuildWare {
                    item_no,
                    count,
                    max: 12,
                    price,
                })
                .collect(),
            complete: true,
            ..Default::default()
        });
        SceneSnapshot {
            shop: Some(shop),
            ..Default::default()
        }
    }

    /// The colour of the first ware's name with the list's focus on `focus`.
    fn first_name_colour(app: &mut App, focus: ShopFocus) -> Color {
        app.world_mut().resource_mut::<ShopScreenState>().focus = focus;
        app.update();
        let world = app.world_mut();
        world
            .query::<(&ShopText, &TextColor)>()
            .iter(world)
            .find(|(tag, _)| matches!(tag.0, ShopTextRole::RowName(0)))
            .map(|(_, colour)| colour.0)
            .expect("a first row name")
    }

    #[test]
    fn a_guild_ware_turns_orange_while_counted_and_confirmed() {
        let mut app = listing_app(guild_snapshot(&[(848, 2, 0)]));
        for (focus, colour) in [
            (ShopFocus::List, theme::LIST_TEXT),
            (ShopFocus::Quantity, theme::PICKED_NAME),
            (ShopFocus::Confirm, theme::PICKED_NAME),
            (ShopFocus::List, theme::LIST_TEXT),
        ] {
            assert_eq!(first_name_colour(&mut app, focus), colour, "{focus:?}");
        }
    }

    #[test]
    fn a_shopkeeper_ware_stays_white_while_counted() {
        let mut app = listing_app(SceneSnapshot {
            shop: Some(shop_with(&[(0, 4148, 0)])),
            ..Default::default()
        });
        for focus in [ShopFocus::Quantity, ShopFocus::Confirm] {
            assert_eq!(
                first_name_colour(&mut app, focus),
                theme::LIST_TEXT,
                "{focus:?}"
            );
        }
    }

    #[test]
    fn guild_buy_rows_carry_stock_and_a_sold_out_ware_is_not_sellable() {
        let snap = guild_snapshot(&[(848, 2, 2_709), (850, 0, 7_350)]);
        let rows = rows_for(ShopMode::Buy, &snap);
        assert_eq!(
            rows.iter()
                .map(|r| (r.index, r.item_no, r.price, r.quantity, r.sellable))
                .collect::<Vec<_>>(),
            vec![(0, 848, 2_709, 2, true), (1, 850, 7_350, 0, false)]
        );
        assert_eq!(
            rows_for(ShopMode::Sell, &snap)
                .iter()
                .map(|r| r.item_no)
                .collect::<Vec<_>>(),
            [INVENTORY_ROW_ITEM],
            "before its list arrives, the guild's Sell side holds the inventory row"
        );
    }

    #[test]
    fn a_guild_window_names_itself_in_the_help_bar() {
        let screen = ShopScreenState {
            focus: ShopFocus::List,
            ..Default::default()
        };
        let guild = guild_snapshot(&[(848, 2, 2_709)]);
        let plain = SceneSnapshot {
            shop: Some(shop_with(&[(0, 4096, 100)])),
            ..Default::default()
        };
        assert_eq!(
            help_bar_content(&screen, &guild).map(|(title, _)| title),
            Some("Guild Shop".to_string())
        );
        assert_eq!(
            help_bar_content(&screen, &plain).map(|(title, _)| title),
            Some("Shop".to_string())
        );
    }

    #[test]
    fn a_guild_offers_both_sides_before_either_list_arrives() {
        let snap = guild_snapshot(&[]);
        let shown = picker_list(&ShopScreenState::opened(), &snap).expect("picker");
        assert!(shown.rows.iter().all(|row| row.enabled));
    }

    #[test]
    fn a_guild_sell_list_leaves_the_help_line_blank_until_a_sale_is_sized() {
        let snap = guild_snapshot(&[]);
        let mut screen = ShopScreenState::opened();
        screen.move_menu_cursor(1);
        screen.enter_list();
        assert_eq!(
            help_bar_content(&screen, &snap),
            Some(("Guild Shop".to_string(), String::new()))
        );
        for focus in [ShopFocus::Quantity, ShopFocus::Confirm] {
            screen.focus = focus;
            assert_eq!(
                help_bar_content(&screen, &snap).map(|(_, hint)| hint),
                Some("Sell merchandise.".to_string())
            );
        }
    }

    #[test]
    fn a_guild_list_on_its_way_or_a_guild_stack_list_holds_focus_while_empty() {
        let mut snap = guild_snapshot(&[]);
        let mut screen = ShopScreenState {
            focus: ShopFocus::List,
            ..Default::default()
        };
        if let Some(guild) = snap.shop.as_mut().and_then(|shop| shop.guild.as_mut()) {
            guild.complete = false;
        }
        assert!(
            holds_empty_list(&screen, &snap),
            "the buy list is on its way"
        );
        screen.clamp(0, holds_empty_list(&screen, &snap));
        assert_eq!(screen.focus, ShopFocus::List);
        if let Some(guild) = snap.shop.as_mut().and_then(|shop| shop.guild.as_mut()) {
            guild.complete = true;
        }
        assert!(
            !holds_empty_list(&screen, &snap),
            "an empty complete buy list"
        );
        screen.mode = ShopMode::Sell;
        screen.guild_sell = GuildSellView::Item(858);
        assert!(holds_empty_list(&screen, &snap));
        let plain = SceneSnapshot {
            shop: Some(shop_with(&[])),
            ..Default::default()
        };
        assert!(!holds_empty_list(&screen, &plain));
    }

    #[test]
    fn guild_sell_prices_show_on_every_stack_the_guild_buys() {
        let hide = ShopRow {
            index: 42,
            item_no: 858,
            price: 187,
            quantity: 1,
            sellable: true,
            guild_rank: None,
        };
        let inventory_row = ShopRow {
            item_no: INVENTORY_ROW_ITEM,
            price: 0,
            ..hide
        };
        let mut s = ShopScreenState::opened();
        s.mode = ShopMode::Sell;
        assert_eq!(row_price(&hide, &s, true), "187 G");
        assert_eq!(row_price(&inventory_row, &s, true), "");
        s.guild_sell = GuildSellView::Item(858);
        assert_eq!(row_price(&hide, &s, true), "187 G");
        s.guild_sell = GuildSellView::Inventory;
        assert_eq!(row_price(&hide, &s, true), "187 G");
        let unlisted = ShopRow {
            price: 0,
            sellable: false,
            ..hide
        };
        assert_eq!(row_price(&unlisted, &s, true), "");
    }

    #[test]
    fn an_emptied_guild_stack_list_keeps_the_bar_on_its_first_row() {
        for view in [GuildSellView::Item(858), GuildSellView::Merchandise] {
            let mut app = App::new();
            app.init_resource::<Assets<Image>>()
                .init_resource::<ItemDatRoot>()
                .init_resource::<ItemIconCache>()
                .insert_resource(SceneState {
                    snapshot: guild_snapshot(&[]),
                    ..Default::default()
                })
                .insert_resource(ShopScreenState {
                    mode: ShopMode::Sell,
                    focus: ShopFocus::List,
                    guild_sell: view,
                    ..Default::default()
                })
                .add_systems(Startup, spawn_shop_panel)
                .add_systems(Update, update_shop_panel_system);
            app.update();
            let mut bars = app.world_mut().query::<(&ShopRowBar, &Visibility)>();
            let shown: Vec<usize> = bars
                .iter(app.world())
                .filter(|(_, v)| **v != Visibility::Hidden)
                .map(|(bar, _)| bar.0)
                .collect();
            match view {
                GuildSellView::Merchandise => {
                    assert_eq!(shown, [0], "the inventory row has the cursor")
                }
                _ => assert_eq!(shown, [0], "the blank first row keeps the cursor"),
            }
        }
    }

    #[test]
    fn the_list_stays_clear_of_the_log_at_each_size_and_scale() {
        use crate::hud::row_budget_probe::{app, assert_budgeted, cases};
        const LISTED: u16 = 30;
        let wares: Vec<(u8, u16, u32)> = (0..LISTED).map(|i| (i as u8, 4096 + i, 10)).collect();
        for (window, scale) in cases() {
            let mut laid = app(window, scale);
            laid.insert_resource(kuluu_render_ui::input_mode::InputMode::World)
                .insert_resource(SceneState {
                    snapshot: SceneSnapshot {
                        shop: Some(shop_with(&wares)),
                        ..Default::default()
                    },
                    ..Default::default()
                })
                .insert_resource(ShopScreenState {
                    focus: ShopFocus::List,
                    ..ShopScreenState::opened()
                })
                .add_plugins(ShopPresentationPlugin::new(Startup));
            for cursor in [0, usize::from(LISTED) - 1, 0] {
                laid.world_mut()
                    .resource_mut::<ShopScreenState>()
                    .set_cursor(cursor, usize::from(LISTED));
                let case = format!("{window} x{scale} cursor {cursor}");
                let visible = assert_budgeted::<ShopPanel>(
                    &mut laid,
                    scale,
                    LIST_ROWS,
                    list_view::ROW_HEIGHT_PX,
                    &case,
                );
                let start = laid.world().resource::<ShopScreenState>().viewport.start;
                assert!(
                    (start..start + visible).contains(&cursor),
                    "{case}: {start}"
                );
            }
        }
    }
}
