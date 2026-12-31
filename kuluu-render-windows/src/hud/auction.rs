//! Retail-faithful Auction House screens (beads kuluu-gxm1 / kuluu-oqdr).
//!
//! Oracle: untracked note auction-house.md — every
//! user-visible string below is noted there (unverified lead) or marked provisional.
//! Rendering reads `SceneSnapshot::auction` + [`AuctionScreenState`]; the
//! client's text input layer drives focus and
//! emits the `Ah*` `AgentCommand`s.

use crate::hud::list_hover::ListHover;
use crate::hud::style::pt;
use crate::hud::tinted_text::{add_tinted_text, write_game_text, TintedText};
use bevy::picking::events::PointerRelease;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
pub use depleted::CHAT_DEPLETED_ITEM;
use ffxi_proto::decode::{
    AugmentBadges, AUCTION_RESULT_REFUSED, AUCTION_RESULT_SALES_FULL, AUCTION_RESULT_UNAVAILABLE,
};
use kuluu_render_ui::row_budget::{BudgetCard, BudgetFixed, BudgetFrame, RowBudget, UncutCard};
use kuluu_snapshot::{AhSaleView, SceneSnapshot};
use std::collections::{BTreeMap, HashMap};

use ffxi_dat::item_dat::LogArticle;
use ffxi_dat::MenuTextTable;

use crate::hud::bazaar_view::group_digits;
use crate::hud::chrome::menu_frame;
use crate::hud::detail_badges::{spawn_title_row, DetailBadges, TitleInset};
use crate::hud::digit_spinner::{self, DigitSpinner, SpinnerSlot, SpinnerUnit};
use crate::hud::item_dat_root::{ItemDatRoot, ItemIconCache};
use crate::hud::item_name_tone::{self, EquipNeeds, ItemNameTone, Wearer};
use crate::hud::item_screen::{
    add_detail_icon_plates, detail_body_text, detail_card_text, detail_columns_frame,
    spawn_detail_columns, CoversCompassClock, KeptEmptyPlate, DETAIL_WIDTH_PX,
};
use crate::hud::item_ui::{self, transparent_placeholder};
use crate::hud::layout::{HudPlace, HudRegion};
use crate::hud::list_view;
use crate::hud::menu_list::{self, MenuList, MenuListRow, MenuListSet};
use crate::hud::style::{self, theme};
use kuluu_render_core::snapshot::{EventLog, SceneState, ToastEvent};

mod depleted;
mod list_box;
#[path = "auction/market.rs"]
pub mod market;
mod menu_memory;
pub mod sort_memory;
pub use market::{
    sale_menu_help, same_market, zone_market, SaleMenuRows, ITEM_MENU_STOP_SALE, SALE_MENU_LEN,
    SALE_MENU_PRICE_HISTORY, SALE_MENU_STOP_SALE, STOP_SALE_QUESTION,
};

// ---------------------------------------------------------------------------
// Category tree
// ---------------------------------------------------------------------------

/// One browsable leaf: the reference display label (untracked note) and LSB's wire category id
/// (vendor/server/docs/Auction Categories.txt).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AhLeaf {
    pub label: &'static str,
    pub id: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AhNode {
    Leaf(AhLeaf),
    Menu {
        label: &'static str,
        children: &'static [AhNode],
    },
}

impl AhNode {
    /// The mode label of a category list. The reference titles two lists with other words than
    /// their rows.
    pub fn title(&self) -> &'static str {
        match self {
            AhNode::Menu { children, .. } if *children == SCROLLS => "Magic Scrolls",
            AhNode::Menu { children, .. } if *children == OTHERS => "Misc.",
            _ => self.label(),
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            AhNode::Leaf(l) => l.label,
            AhNode::Menu { label, .. } => label,
        }
    }
}

const fn leaf(label: &'static str, id: u8) -> AhNode {
    AhNode::Leaf(AhLeaf { label, id })
}

const AMMO_MISC: &[AhNode] = &[
    leaf("Ammunition", 15),
    leaf("Fishing Gear", 47),
    leaf("Pet Items", 48),
    leaf("Grips", 62),
];

const WEAPONS: &[AhNode] = &[
    leaf("Hand-to-Hand", 1),
    leaf("Daggers", 2),
    leaf("Swords", 3),
    leaf("Great Swords", 4),
    leaf("Axes", 5),
    leaf("Great Axes", 6),
    leaf("Scythes", 7),
    leaf("Polearms", 8),
    leaf("Katana", 9),
    leaf("Great Katana", 10),
    leaf("Clubs", 11),
    leaf("Staves", 12),
    leaf("Ranged", 13),
    leaf("Instruments", 14),
    AhNode::Menu {
        label: "Ammo&Misc.",
        children: AMMO_MISC,
    },
];

// Retail equip-slot order (Neck 3rd, Waist 6th), NOT LSB id order.
// The retail order is unverified.
const ARMOR: &[AhNode] = &[
    leaf("Shields", 16),
    leaf("Head", 17),
    leaf("Neck", 22),
    leaf("Body", 18),
    leaf("Hands", 19),
    leaf("Waist", 23),
    leaf("Legs", 20),
    leaf("Feet", 21),
    leaf("Back", 26),
    leaf("Earrings", 24),
    leaf("Rings", 25),
];

const SCROLLS: &[AhNode] = &[
    leaf("White Magic", 28),
    leaf("Black Magic", 29),
    leaf("Songs", 32),
    leaf("Ninjutsu", 31),
    leaf("Summoning", 30),
    leaf("Dice", 60),
    leaf("Geomancy", 45),
];

const MATERIALS: &[AhNode] = &[
    leaf("Smithing", 38),
    leaf("Goldsmithing", 39),
    leaf("Clothcraft", 40),
    leaf("Leathercraft", 41),
    leaf("Bonecraft", 42),
    leaf("Woodworking", 43),
    leaf("Alchemy", 44),
    leaf("Alchemy 2", 63),
];

const MEALS: &[AhNode] = &[
    leaf("Meat & Eggs", 52),
    leaf("Seafood", 53),
    leaf("Vegetables", 54),
    leaf("Soups", 55),
    leaf("Breads & Rice", 56),
    leaf("Sweets", 57),
    leaf("Drinks", 58),
];

const FOOD: &[AhNode] = &[
    AhNode::Menu {
        label: "Meals",
        children: MEALS,
    },
    leaf("Ingredients", 59),
    leaf("Fish", 51),
];

const OTHERS: &[AhNode] = &[
    leaf("Misc.", 46),
    leaf("Misc. 2", 64),
    leaf("Misc. 3", 65),
    leaf("Beast-made", 50),
    leaf("Cards", 36),
    leaf("Ninja Tools", 49),
    leaf("Cursed Items", 37),
    leaf("Automaton", 61),
];

pub const AH_CATEGORY_ROOT: &[AhNode] = &[
    AhNode::Menu {
        label: "Weapons",
        children: WEAPONS,
    },
    AhNode::Menu {
        label: "Armor",
        children: ARMOR,
    },
    AhNode::Menu {
        label: "Scrolls",
        children: SCROLLS,
    },
    leaf("Medicines", 33),
    leaf("Furnishings", 34),
    AhNode::Menu {
        label: "Materials",
        children: MATERIALS,
    },
    AhNode::Menu {
        label: "Food",
        children: FOOD,
    },
    leaf("Crystals", 35),
    AhNode::Menu {
        label: "Others",
        children: OTHERS,
    },
];

/// The child list of the menu at `path` (indices of Menu nodes from the root);
/// `None` if the path crosses a leaf or runs off a list.
pub fn menu_children(path: &[usize]) -> Option<&'static [AhNode]> {
    let mut nodes = AH_CATEGORY_ROOT;
    for &idx in path {
        match nodes.get(idx)? {
            AhNode::Menu { children, .. } => nodes = children,
            AhNode::Leaf(_) => return None,
        }
    }
    Some(nodes)
}

/// The reference display label of a wire category id.
pub fn category_label(id: u8) -> Option<&'static str> {
    fn walk(nodes: &'static [AhNode], id: u8) -> Option<&'static str> {
        for node in nodes {
            match node {
                AhNode::Leaf(l) if l.id == id => return Some(l.label),
                AhNode::Leaf(_) => {}
                AhNode::Menu { children, .. } => {
                    if let Some(hit) = walk(children, id) {
                        return Some(hit);
                    }
                }
            }
        }
        None
    }
    walk(AH_CATEGORY_ROOT, id)
}

/// Every leaf category id in the tree, tree order.
pub fn leaf_ids() -> Vec<u8> {
    fn walk(nodes: &'static [AhNode], out: &mut Vec<u8>) {
        for node in nodes {
            match node {
                AhNode::Leaf(l) => out.push(l.id),
                AhNode::Menu { children, .. } => walk(children, out),
            }
        }
    }
    let mut out = Vec::new();
    walk(AH_CATEGORY_ROOT, &mut out);
    out
}

/// Whether the category belongs to the Armor menu: Shields through Rings.
pub fn is_armor_category(id: u8) -> bool {
    (16..=26).contains(&id)
}

/// Whether the category gets the equipment sort menu (Damage/Delay/Level/Job/
/// Race) — the Weapons + Armor subtrees. Others get Alphabetical only.
pub fn is_equipment_category(id: u8) -> bool {
    (1..=26).contains(&id) || matches!(id, 47 | 48 | 62)
}

// ---------------------------------------------------------------------------
// Retail strings (untracked note, unverified lead; provisional ones marked)
// ---------------------------------------------------------------------------

pub const AH_ROOT_TITLE: &str = "Auction";
pub const ROOT_BID: &str = "Bid";
pub const ROOT_SELL: &str = "Sell";
pub const ROOT_SALES_STATUS: &str = "Sales Status";
pub const HELP_BID: &str = "View all merchandise up for auction.";
pub const HELP_SELL: &str = "Place unwanted items on auction.";
pub const HELP_SALES_STATUS: &str = "Check your items currently placed on auction.";

pub const HELP_SELECT_ITEM: &str = kuluu_snapshot::prompt_text::SELECT_AN_ITEM;
pub const HELP_PRICE_SET: &str = "Specify the price.";
/// Sell/Cancel prompt help lines (kuluu-next-7c0, ah-sell-20261028 r13/r14).
pub const HELP_SELL_CONFIRM: &str = "Sell this merchandise?";
pub const HELP_SELL_CANCEL: &str = "Cancel search.";
pub const SELL_CONFIRM_SELL: &str = "Sell";
pub const SELL_CONFIRM_CANCEL: &str = "Cancel";
pub const HELP_HISTORY_TABLE: &str =
    "Sales data for the last ten transactions of selected merchandise.";

pub const ITEM_MENU_PRICE_HISTORY: &str = "Price History";
pub const ITEM_MENU_BID: &str = "Bid";
pub const ITEM_MENU_SORT: &str = "Sort";
pub const HELP_ITEM_PRICE_HISTORY: &str = "View recent sales data for this merchandise.";
pub const HELP_ITEM_BID: &str = "Place a bid on this merchandise.";
/// Reset List help in the reference armor Sort menu (as2).
pub const HELP_ITEM_SORT_RESET: &str = "Return to list of merchandise on auction.";
pub const HELP_ITEM_SORT: &str = "Rearrange the order of listed items.";

pub const SORT_RESET: &str = "Reset List";
pub const SORT_BY_DAMAGE: &str = "By Damage";
pub const SORT_BY_DELAY: &str = "By Delay";
pub const SORT_BY_DEFENSE: &str = "By Defense";
pub const SORT_BY_RESISTANCE: &str = "By Resistance";
pub const SORT_BY_LEVEL: &str = "By Level";
pub const SORT_JOB: &str = "Job";
pub const SORT_RACE: &str = "Race";
pub const HELP_SORT_DAMAGE: &str = "Sort by highest damage rating.";
pub const HELP_SORT_DELAY: &str = "Sort by shortest delay.";
/// Armor Sort row help, read from the reference armor Sort menu.
pub const HELP_SORT_DEFENSE: &str = "Sort by highest defense rating.";
pub const HELP_SORT_RESISTANCE: &str = "Sort by elemental resistance.";
pub const HELP_SORT_LEVEL: &str = "Sort by highest required level.";
pub const HELP_SORT_JOB: &str = "Narrow down list to weapons usable by current job.";
// The record only captured "…by your race."; full phrasing provisional.
pub const HELP_SORT_RACE: &str = "Narrow down list to weapons usable by your race.";

pub const BUSY_DOWNLOADING: &str = "Downloading data ..";
pub const BUSY_PLACING_BID: &str = "Placing bid ...";
/// The animated-dot chrome around the busy text (static approximation of the
/// reference spinner frames).
pub const BUSY_PREFIX: &str = "\u{b7}\u{b7}\u{25cf}\u{25cf} ";
pub const BUSY_SUFFIX: &str = " \u{25cf}\u{25cf}\u{b7}\u{b7}";

pub const PRICE_HISTORY_TITLE: &str = "Price History";
pub const HISTORY_EMPTY: &str = "No applicable entries.";
pub const SALES_STATUS_EMPTY: &str = "You have no items up for auction.";

pub const CHAT_MERCH_PLACED: &str = "Merchandise placed on auction.";
pub const CHAT_POLICY_LINES: [&str; 3] = [
    "If merchandise remains unsold after 30 weeks (Vana'diel time), it will be returned to your current residence.",
    "If a successful bid is made, the proceeds from the sale will be delivered to your current residence.",
    "Signed items will lose their signature after being purchased.",
];
pub const CHAT_SELL_FAILED: &str = "Failed to place merchandise on auction.";
/// Log mode the reference printed [`CHAT_SELL_FAILED`] in.
pub const SELL_FAILED_LOG_MODE: u8 = 121;
pub const CHAT_PARTIAL_STACK: &str =
    "You can only place a single item or a set of 12 such items on auction.";

/// The notice for a partial stack of an item that stacks to `stack_size`.
pub fn partial_stack_text(stack_size: u32) -> String {
    format!("You can only place a single item or a set of {stack_size} such items on auction.")
}

pub fn chat_bid_failed(item: &str, price: u32) -> String {
    format!("You were unable to buy the {item} for {price} gil.")
}

/// The result line the reference prints after a successful bid.
pub fn chat_bid_bought(item: &str, price: u32) -> String {
    format!("You buy the {item} for {price} gil.")
}

/// The question Price Set asks before a bid is sent, as in
/// "Make a bid of 3 gil / for the rabbit hide?". The reference breaks it after
/// the price, where the next word still has room on the first line.
pub fn bid_confirm_text(item: &str, price: u32) -> String {
    format!("Make a bid of {} gil\nfor the {item}?", group_digits(price))
}

/// Single-item wording from the baseline reference prompt (kuluu-next-ed7,
/// ah-sell-20261028 r15). The stack wording is still unobserved there.
pub fn fee_confirm_text(stack_quantity: Option<u32>, fee: u32) -> String {
    match stack_quantity {
        Some(qty) => {
            format!("The total transaction fee for a set of {qty} items is {fee} gil.")
        }
        None => format!("You have to pay a transaction fee of {fee} gil."),
    }
}

pub fn place_confirm_text(item: &str, price: u32) -> String {
    format!(
        "Place {item} up on auction for {} gil?",
        group_digits(price)
    )
}

pub const CONFIRM_YES: &str = "Yes";
pub const CONFIRM_NO: &str = "No";

/// Top-level category help follows the observed "View weapons on auction."
/// pattern. Only used when the install's help table is unavailable.
pub fn category_menu_help(label: &str) -> String {
    format!("View {} on auction.", label.to_lowercase())
}

pub const HELP_H2H: &str = "Knuckles, claws, and other hand-to-hand weapons.";
/// Bid > Food row help observed on the reference.
pub const HELP_MEALS: &str = "View meals on auction.";
pub const HELP_INGREDIENTS: &str = "View ingredients on auction.";
/// Generic help for a sub-row with no help-table entry.
pub const HELP_SELECT_CATEGORY: &str = "Select a category.";

/// The entry of the menu help table (`ffxi_dat::menu_text::MENU_HELP_FILE_ID`)
/// that a category row draws as its help. The game's table holds one auction
/// line per category ("View soups on auction.", "Rings, etc."). The pinned
/// reference was read on every root row and on sampled rows of each submenu,
/// including Ammo&Misc., Dice and Geomancy, whose lines do not follow the
/// pattern; the indices hold on the identified retail-2026-09 to retail-2026-11 installs.
pub fn category_help_index(node: &AhNode) -> Option<u16> {
    let menu = |children: &[AhNode]| -> Option<u16> {
        const MENUS: &[(&[AhNode], u16)] = &[
            (WEAPONS, 518),
            (ARMOR, 519),
            (SCROLLS, 520),
            (MATERIALS, 523),
            (FOOD, 524),
            (OTHERS, 526),
            (MEALS, 545),
            (AMMO_MISC, 588),
        ];
        MENUS
            .iter()
            .find(|(menu, _)| *menu == children)
            .map(|&(_, index)| index)
    };
    match node {
        AhNode::Menu { children, .. } => menu(children),
        AhNode::Leaf(leaf) => Some(match leaf.id {
            // Weapons: Hand-to-Hand .. Instruments.
            id @ 1..=14 => 573 + u16::from(id),
            15 => 531, // Ammunition
            47 => 532, // Fishing Gear
            48 => 533, // Pet Items
            62 => 655, // Grips
            16 => 534, // Shields
            17 => 535, // Head
            22 => 536, // Neck
            18 => 537, // Body
            19 => 538, // Hands
            23 => 539, // Waist
            20 => 540, // Legs
            21 => 541, // Feet
            26 => 542, // Back
            24 => 543, // Earrings
            25 => 544, // Rings
            28 => 555, // White Magic
            29 => 556, // Black Magic
            32 => 557, // Songs
            31 => 558, // Ninjutsu
            30 => 559, // Summoning
            60 => 639, // Dice
            45 => 699, // Geomancy
            33 => 521, // Medicines
            34 => 522, // Furnishings
            // Materials: Smithing .. Alchemy.
            id @ 38..=44 => 522 + u16::from(id),
            63 => 805, // Alchemy 2
            // Meals: Meat & Eggs .. Drinks.
            id @ 52..=58 => 515 + u16::from(id),
            59 => 546, // Ingredients
            51 => 547, // Fish
            35 => 525, // Crystals
            46 => 549, // Misc.
            64 => 806, // Misc. 2
            65 => 987, // Misc. 3
            50 => 550, // Beast-made
            36 => 551, // Cards
            49 => 552, // Ninja Tools
            37 => 553, // Cursed Items
            61 => 652, // Automaton
            _ => return None,
        }),
    }
}

/// A category row's help: the install's line when the table has one, else
/// the observed wording or the generic line.
fn category_help(path: &[usize], node: &AhNode, table: Option<&MenuTextTable>) -> String {
    if let Some(text) = category_help_index(node)
        .and_then(|index| table?.get(index))
        .filter(|text| !text.is_empty())
    {
        return text.to_string();
    }
    match node {
        node if path.is_empty() => category_menu_help(node.label()),
        AhNode::Leaf(l) if l.id == 1 => HELP_H2H.to_string(),
        AhNode::Menu { children, .. } if *children == MEALS => HELP_MEALS.to_string(),
        AhNode::Leaf(l) if l.id == 59 => HELP_INGREDIENTS.to_string(),
        _ => HELP_SELECT_CATEGORY.to_string(),
    }
}

// ---------------------------------------------------------------------------
// Sort menu
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortChoice {
    /// Clear the params: LSB then orders by ascending itemid (the reference's
    /// natural order).
    Reset,
    /// Server-side ORDER BY param (`ffxi_proto::search::SORT_*`).
    Param(u32),
    /// Client-side narrow (LSB comments: Job/Race filter client-side).
    JobFilter,
    RaceFilter,
}

/// The rows of the Sort menu. A category without equipment has none: its item
/// menu row orders the list at once.
pub fn sort_rows(category: u8) -> Vec<(&'static str, SortChoice, String)> {
    use ffxi_proto::search as s;
    if is_armor_category(category) {
        vec![
            (
                SORT_RESET,
                SortChoice::Reset,
                HELP_ITEM_SORT_RESET.to_string(),
            ),
            (
                SORT_BY_DEFENSE,
                SortChoice::Param(s::SORT_DEFENSE_DESC),
                HELP_SORT_DEFENSE.to_string(),
            ),
            (
                SORT_BY_RESISTANCE,
                SortChoice::Param(s::SORT_RESISTANCE_DESC),
                HELP_SORT_RESISTANCE.to_string(),
            ),
            (
                SORT_BY_LEVEL,
                SortChoice::Param(s::SORT_LEVEL_DESC),
                HELP_SORT_LEVEL.to_string(),
            ),
            (SORT_JOB, SortChoice::JobFilter, HELP_SORT_JOB.to_string()),
            (
                SORT_RACE,
                SortChoice::RaceFilter,
                HELP_SORT_RACE.to_string(),
            ),
        ]
    } else if is_equipment_category(category) {
        vec![
            (SORT_RESET, SortChoice::Reset, HELP_ITEM_SORT.to_string()),
            (
                SORT_BY_DAMAGE,
                SortChoice::Param(s::SORT_DAMAGE_DESC),
                HELP_SORT_DAMAGE.to_string(),
            ),
            (
                SORT_BY_DELAY,
                SortChoice::Param(s::SORT_DELAY),
                HELP_SORT_DELAY.to_string(),
            ),
            (
                SORT_BY_LEVEL,
                SortChoice::Param(s::SORT_LEVEL_DESC),
                HELP_SORT_LEVEL.to_string(),
            ),
            (SORT_JOB, SortChoice::JobFilter, HELP_SORT_JOB.to_string()),
            (
                SORT_RACE,
                SortChoice::RaceFilter,
                HELP_SORT_RACE.to_string(),
            ),
        ]
    } else {
        Vec::new()
    }
}

// ---------------------------------------------------------------------------
// Dates
// ---------------------------------------------------------------------------

/// `YY/M/D` (e.g. `26/8/4`) from a unix `sell_date`, as the calendar day in
/// the host's local timezone at that instant.
pub fn format_sell_date(unix: u32) -> String {
    format_sell_date_in(&chrono::Local, unix)
}

/// [`format_sell_date`] for an explicit timezone, so tests need no host zone.
pub fn format_sell_date_in<Tz: chrono::TimeZone>(tz: &Tz, unix: u32) -> String {
    use chrono::Datelike;
    match tz.timestamp_opt(i64::from(unix), 0).single() {
        Some(dt) => format!(
            "{:02}/{}/{}",
            dt.year().rem_euclid(100),
            dt.month(),
            dt.day()
        ),
        None => format!("unix {unix}"),
    }
}

/// Seller/buyer names ellipsize past this width (record: `Firedra…`).
pub const HISTORY_NAME_MAX: usize = 7;

pub fn ellipsize(name: &str, max: usize) -> String {
    if name.chars().count() <= max {
        name.to_string()
    } else {
        let cut: String = name.chars().take(max).collect();
        format!("{cut}\u{2026}")
    }
}

/// One rendered price-history row: `date  seller -> buyer  price G`.
pub fn history_row_text(sale: &AhSaleView) -> String {
    history_row_text_in(&chrono::Local, sale)
}

/// [`history_row_text`] for an explicit timezone.
pub fn history_row_text_in<Tz: chrono::TimeZone>(tz: &Tz, sale: &AhSaleView) -> String {
    format!(
        "{}  {} \u{2192} {}",
        format_sell_date_in(tz, sale.sell_date),
        ellipsize(&sale.seller, HISTORY_NAME_MAX),
        ellipsize(&sale.buyer, HISTORY_NAME_MAX),
    )
}

// ---------------------------------------------------------------------------
// Screen state
// ---------------------------------------------------------------------------

pub const CATALOG_ROWS: usize = 10;
pub const SALES_SLOTS: usize = kuluu_snapshot::AH_SALES_SLOT_COUNT;
/// Widest dock menu (the 15-entry Weapons list).
pub const MAX_DOCK_ROWS: usize = 16;
pub const HISTORY_ROWS: usize = 10;

/// GP_CLI_COMMAND_AUC::validate's Commission/BidPrice cap.
pub const PRICE_CAP: u32 = ffxi_proto::decode::AUCTION_PRICE_MAX;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum YesNo {
    Yes,
    No,
}

impl YesNo {
    pub fn toggled(self) -> Self {
        match self {
            YesNo::Yes => YesNo::No,
            YesNo::No => YesNo::Yes,
        }
    }
}

/// The inventory item being listed for sale.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SellPick {
    pub inv_slot: u8,
    pub item_no: u16,
    pub quantity: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub enum CatalogOverlay {
    ItemMenu { cursor: usize },
    Sort { cursor: usize },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HistoryReturn {
    Catalog,
    /// Price History from the side menu of the Sales Status listing in
    /// `slot`. Escape returns to the list, not to the side menu.
    SalesStatus {
        slot: usize,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum AhScreen {
    Root {
        cursor: usize,
    },
    /// Browsing the category tree in the right dock. `path` = Menu indices
    /// from the tree root ([] = the 9-entry top level).
    Category {
        path: Vec<usize>,
        cursor: usize,
    },
    Catalog {
        cursor: usize,
        overlay: Option<CatalogOverlay>,
    },
    History {
        return_to: HistoryReturn,
    },
    BidPrice {
        item_no: u16,
        stack: bool,
        spinner: DigitSpinner,
    },
    /// The reference asks before it sends a bid, with the cursor on No
    /// `spinner` restores Price Set on No.
    BidConfirm {
        item_no: u16,
        stack: bool,
        spinner: DigitSpinner,
        cursor: YesNo,
    },
    SellList {
        cursor: usize,
    },
    SellPrice {
        sell: SellPick,
        stack: bool,
        spinner: DigitSpinner,
    },
    /// The reference Sell/Cancel prompt after Price Set; AskCommit leaves
    /// only on Sell (`Yes`). Opens on Cancel (`No`) (kuluu-next-7c0).
    SellConfirm {
        sell: SellPick,
        stack: bool,
        price: u32,
        cursor: YesNo,
    },
    FeeConfirm {
        sell: SellPick,
        stack: bool,
        price: u32,
        cursor: YesNo,
    },
    /// Default cursor Yes is provisional (observation record open question 1).
    PlaceConfirm {
        sell: SellPick,
        stack: bool,
        price: u32,
        cursor: YesNo,
    },
    SalesStatus {
        cursor: usize,
    },
    /// The Auction side menu of the listing in `slot`: Price History and Stop
    /// Sale, with the Sales Status list drawn behind it.
    SaleMenu {
        slot: usize,
        cursor: usize,
    },
    /// "Remove merchandise from auction?" over the Sales Status list. It opens
    /// on No; Yes sends one cancel for `slot`.
    StopSaleConfirm {
        slot: usize,
        cursor: YesNo,
    },
}

/// Draws the auction window, projects the sellable inventory, echoes auction
/// results to chat and turns pointer input on its rows into
/// [`AuctionRowActivated`]. The auction input owner drives
/// [`AuctionScreenState`]. Without this plugin no auction window spawns.
pub struct AuctionPresentationPlugin {
    spawn_schedule: bevy::ecs::schedule::InternedScheduleLabel,
}

impl AuctionPresentationPlugin {
    /// `schedule` spawns the window; the host despawns `InGameEntity` roots.
    pub fn new(schedule: impl bevy::ecs::schedule::ScheduleLabel) -> Self {
        Self {
            spawn_schedule: schedule.intern(),
        }
    }
}

impl Plugin for AuctionPresentationPlugin {
    fn build(&self, app: &mut App) {
        add_tinted_text(app);
        add_detail_icon_plates(app);
        if !app.is_plugin_added::<menu_list::MenuListPlugin>() {
            app.add_plugins(menu_list::MenuListPlugin);
        }
        list_box::add_grip(app);
        app.init_resource::<AuctionScreenState>()
            .init_resource::<AuctionSellInventory>()
            .init_resource::<AuctionEventCursor>()
            .init_resource::<list_box::AhListPage>()
            .add_message::<AuctionRowActivated>()
            .add_systems(self.spawn_schedule, spawn_auction_screen)
            .add_systems(
                Update,
                (
                    (
                        rebuild_sell_inventory,
                        cache_listing_facts,
                        menu_memory::follow_auction_budget,
                        update_auction_screen,
                        list_box::update_scrollbar,
                    )
                        .chain()
                        .before(MenuListSet),
                    size_history_lines,
                    auction_chat_echo_system,
                    auction_mouse_hover_system,
                    auction_mouse_click_system,
                ),
            );
    }
}

/// The item menu row last used, and the list row it was used on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItemMenuUse {
    pub item_id: u16,
    pub stack: bool,
    pub row: usize,
}

#[derive(Resource, Debug, Clone, PartialEq)]
pub struct AuctionScreenState {
    /// The UI is open (the counter menu was triggered and not yet Esc'd out).
    pub active: bool,
    pub screen: AhScreen,
    /// Path + leaf index of the category currently browsed in the catalog, so
    /// Esc restores the category menu with its cursor remembered and the dock
    /// can render the sibling tab stack.
    pub browse_path: Vec<usize>,
    pub browse_leaf: usize,
    /// Current server-side sort params, re-sent by the Sort menu.
    pub sorts: Vec<u32>,
    /// Client-side Job narrow (LSB: Job/Race filter client-side).
    pub job_filter: bool,
    /// Client-side Race narrow: keeps items the character race can use.
    pub race_filter: bool,
    /// The order kept for each category, which outlives the screen.
    pub sort_memory: sort_memory::AuctionSortMemory,
    /// Item DAT facts for the listed items, filled by `cache_listing_facts`.
    pub item_facts: HashMap<u16, ItemFacts>,
    /// Catalog cursor stashed while History/BidPrice sit on top.
    pub catalog_cursor: usize,
    /// An `AhSell` quote request is in flight; the mode-sync system promotes
    /// Price Set to the fee confirm when the quote lands.
    pub awaiting_quote: bool,
    /// The side-menu row last used on a Sales Status listing; the menu reopens
    /// there.
    pub sale_menu_cursor: usize,
    /// The item menu reopens on this row for the same list row. It ends with
    /// the screen.
    pub item_menu_use: Option<ItemMenuUse>,
    /// The first drawn row of the open Bid or Sell list.
    pub item_view: list_view::ListViewport,
    /// Rows the list has room for. `None` before a layout measured it.
    pub page_rows: Option<usize>,
    /// The row each category menu was left on, by its path. It outlives the
    /// screen and ends at logout.
    pub category_rows: BTreeMap<Vec<usize>, usize>,
    /// The root menu row that was lit last. It has the same lifetime.
    pub root_row: usize,
}

impl Default for AuctionScreenState {
    fn default() -> Self {
        Self {
            active: false,
            screen: AhScreen::Root { cursor: 0 },
            browse_path: Vec::new(),
            browse_leaf: 0,
            sorts: Vec::new(),
            job_filter: false,
            race_filter: false,
            sort_memory: Default::default(),
            item_facts: HashMap::new(),
            catalog_cursor: 0,
            awaiting_quote: false,
            sale_menu_cursor: SALE_MENU_PRICE_HISTORY,
            item_menu_use: None,
            item_view: Default::default(),
            page_rows: None,
            category_rows: BTreeMap::new(),
            root_row: 0,
        }
    }
}

impl AuctionScreenState {
    /// The row the item menu opens on for this list row: the one last used on
    /// it, else Price History.
    pub fn item_menu_row(&self, item_id: u16, stack: bool) -> usize {
        self.item_menu_use
            .filter(|used| used.item_id == item_id && used.stack == stack)
            .map_or(0, |used| used.row)
    }

    /// The leaf currently browsed in the catalog.
    pub fn browse_leaf_node(&self) -> Option<AhLeaf> {
        match menu_children(&self.browse_path)?.get(self.browse_leaf)? {
            AhNode::Leaf(l) => Some(*l),
            AhNode::Menu { .. } => None,
        }
    }
}

/// Up/Down wrap top↔bottom in every AH menu/list (observation record).
pub fn wrap_up(cursor: usize, len: usize) -> usize {
    if len == 0 {
        0
    } else if cursor == 0 {
        len - 1
    } else {
        cursor - 1
    }
}

pub fn wrap_down(cursor: usize, len: usize) -> usize {
    if len == 0 {
        0
    } else {
        (cursor + 1) % len
    }
}

/// One row of the Bid list: an item, offered as one unit or as a full stack.
/// The price history and bid requests carry the row's form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CatalogRow {
    pub item_id: u16,
    pub stack: bool,
    pub listings: u32,
    /// How the row's name reads for the character. Stack rows are always
    /// [`ItemNameTone::Plain`]: the reference draws them in their own colour.
    pub tone: ItemNameTone,
}

/// The Bid row's place in the item menu.
pub const ITEM_MENU_BID_ROW: usize = 1;

/// Whether the item menu offers Bid for the selected catalogue row. The
/// reference dims Bid for any row with no listing, equipment or not, and
/// Enter on it does nothing.
pub fn bid_available(state: &AuctionScreenState, snap: &SceneSnapshot) -> bool {
    let AhScreen::Catalog { cursor, .. } = &state.screen else {
        return false;
    };
    catalog_rows(state, snap)
        .get(*cursor)
        .is_some_and(|row| row.listings > 0)
}

/// The Bid list rows in display order. An item the server reports as
/// stackable gets a stack row after its single row. Tones follow the
/// character's current state, so a job change recolours an open list.
pub fn catalog_rows(state: &AuctionScreenState, snap: &SceneSnapshot) -> Vec<CatalogRow> {
    let wearer = Wearer::from_snapshot(snap);
    filtered_listings(state, snap)
        .iter()
        .flat_map(|listing| {
            let single_tone = state
                .item_facts
                .get(&listing.item_id)
                .map_or(ItemNameTone::Plain, |facts| {
                    item_name_tone::tone(listing.item_id, &facts.equip, &wearer)
                });
            let row = |stack| CatalogRow {
                item_id: listing.item_id,
                stack,
                listings: if stack {
                    listing.stacks_for_sale.unwrap_or_default()
                } else {
                    listing.singles_for_sale
                },
                tone: if stack {
                    ItemNameTone::Plain
                } else {
                    single_tone
                },
            };
            std::iter::once(row(false)).chain(listing.stacks_for_sale.is_some().then(|| row(true)))
        })
        .collect()
}

/// The items of the Bid list rows the window draws: the visible page, none
/// while the list downloads.
pub fn drawn_catalog_items(state: &AuctionScreenState, snap: &SceneSnapshot) -> Vec<u16> {
    let AhScreen::Catalog { cursor, .. } = &state.screen else {
        return Vec::new();
    };
    if !state.active || snap.auction.busy == Some(kuluu_snapshot::AuctionBusy::Downloading) {
        return Vec::new();
    }
    let rows = catalog_rows(state, snap);
    let start = state.item_top(*cursor, rows.len());
    rows.iter()
        .skip(start)
        .take(state.rows())
        .map(|row| row.item_id)
        .collect()
}

// ---------------------------------------------------------------------------
// Sellable inventory
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SellRow {
    pub inv_slot: u8,
    pub item_no: u16,
    pub quantity: u32,
    /// The reference lists every inventory item and dims those it cannot sell.
    pub sellable: bool,
    /// A charged item that is not full, which Enter refuses.
    pub depleted: bool,
}

/// The AH sell picker list, rebuilt on snapshot change while the UI is open.
#[derive(Resource, Debug, Default, Clone)]
pub struct AuctionSellInventory {
    pub rows: Vec<SellRow>,
}

impl AuctionSellInventory {
    /// The list index of a pick, or the first row once the pick has left the
    /// inventory.
    pub fn row_of(&self, sell: &SellPick) -> usize {
        self.rows
            .iter()
            .position(|r| r.inv_slot == sell.inv_slot)
            .unwrap_or(0)
    }
}

/// The linkshell family (item ids 513 to 515), which the reference Sell list
/// always dims.
const LINKSHELL_ITEMS: std::ops::RangeInclusive<u16> = 513..=515;

/// The item resource flag that keeps an item off the auction.
const ITEM_FLAG_NO_AUCTION: u16 = 0x0040;

/// Every LOC_INVENTORY item except gil, each dimmed by its own properties
/// alone, as the reference Sell list does: an equipped slot, a linkshell, the
/// no-auction flag, an augment that adds Ex or a slot status other than the
/// plain one.
///
/// The snapshot reduces the slot status to `locked`, which is any non-zero
/// status. The reference generic list also leaves statuses 5 and 0x1B
/// bright; on their own they are not separated here.
///
/// `facts` supplies the item DAT flags and type once read; until then the
/// server's no-auction flag stands in and no augment is read.
pub fn build_sell_rows(snap: &SceneSnapshot, facts: &HashMap<u16, ItemFacts>) -> Vec<SellRow> {
    let inventory = ffxi_proto::map::container::LOC_INVENTORY;
    let equipped = |index: u8| {
        snap.equipped_refs
            .iter()
            .flatten()
            .any(|equipped| equipped.container == inventory && equipped.container_index == index)
    };
    let no_auction = |item_no: u16| match facts.get(&item_no).and_then(|f| f.flags) {
        Some(flags) => flags & ITEM_FLAG_NO_AUCTION != 0,
        None => !ffxi_vocab::item_flags::auctionable(item_no),
    };
    let augment_adds_ex = |index: u8, item_no: u16| {
        let [kind, sub_kind] = crate::hud::item_ui::augment_header(snap, inventory, index, item_no)
            .unwrap_or_default();
        let item_type = facts.get(&item_no).map_or(0, |f| f.item_type);
        AugmentBadges::decode(item_no, item_type, kind, sub_kind).added_ex
    };
    snap.inventory_main()
        .iter()
        .filter(|it| it.index != 0 && it.item_no != 0 && it.item_no != ffxi_proto::map::GIL_ITEM_NO)
        .map(|it| SellRow {
            inv_slot: it.index,
            item_no: it.item_no,
            quantity: it.quantity,
            depleted: depleted::charges_spent(facts.get(&it.item_no), it.charges_remaining),
            sellable: !it.locked
                && !equipped(it.index)
                && !LINKSHELL_ITEMS.contains(&it.item_no)
                && !no_auction(it.item_no)
                && !augment_adds_ex(it.index, it.item_no),
        })
        .collect()
}

pub fn rebuild_sell_inventory(
    state: Res<SceneState>,
    screen: Res<AuctionScreenState>,
    mut inv: ResMut<AuctionSellInventory>,
) {
    if !state.is_changed() && !screen.is_changed() {
        return;
    }
    if !screen.active {
        if !inv.rows.is_empty() {
            inv.rows.clear();
        }
        return;
    }
    let rows = build_sell_rows(&state.snapshot, &screen.item_facts);
    if rows != inv.rows {
        inv.rows = rows;
    }
}

pub fn item_name(item_no: u16) -> String {
    ffxi_vocab::item_names::lookup(item_no)
        .map(str::to_string)
        .unwrap_or_else(|| format!("Item #{item_no}"))
}

// ---------------------------------------------------------------------------
// Dock (right-side) menu model — shared by rendering, help bar, and input
// ---------------------------------------------------------------------------

/// What the right dock shows for the current screen: rows + the highlighted
/// index (`cursor: None` = display-only, e.g. the catalog tab stack).
pub struct DockView {
    pub title: String,
    pub rows: Vec<String>,
    pub cursor: Option<usize>,
    /// Highlighted-but-unfocused row (the active catalog tab in gold).
    pub active_tab: Option<usize>,
    /// Rows drawn dim; Enter on one does nothing.
    pub disabled: Vec<usize>,
}

pub fn dock_view(state: &AuctionScreenState) -> Option<DockView> {
    match &state.screen {
        AhScreen::Root { cursor } => Some(DockView {
            title: AH_ROOT_TITLE.to_string(),
            rows: vec![
                ROOT_BID.to_string(),
                ROOT_SELL.to_string(),
                ROOT_SALES_STATUS.to_string(),
            ],
            cursor: Some(*cursor),
            active_tab: None,
            disabled: Vec::new(),
        }),
        // The reference titles every side menu "Auction".
        AhScreen::Category { path, cursor } => {
            let children = menu_children(path)?;
            Some(DockView {
                title: AH_ROOT_TITLE.to_string(),
                rows: children.iter().map(|n| n.label().to_string()).collect(),
                cursor: Some(*cursor),
                active_tab: None,
                disabled: Vec::new(),
            })
        }
        AhScreen::Catalog {
            overlay: Some(CatalogOverlay::ItemMenu { cursor }),
            ..
        } => Some(DockView {
            title: AH_ROOT_TITLE.to_string(),
            rows: vec![
                ITEM_MENU_PRICE_HISTORY.to_string(),
                ITEM_MENU_BID.to_string(),
                state.item_menu_sort_label().to_string(),
            ],
            cursor: Some(*cursor),
            active_tab: None,
            disabled: Vec::new(),
        }),
        AhScreen::Catalog {
            overlay: Some(CatalogOverlay::Sort { cursor }),
            ..
        } => {
            let category = state.browse_leaf_node()?.id;
            Some(DockView {
                title: AH_ROOT_TITLE.to_string(),
                rows: sort_rows(category)
                    .iter()
                    .map(|(label, _, _)| label.to_string())
                    .collect(),
                cursor: Some(*cursor),
                active_tab: None,
                disabled: Vec::new(),
            })
        }
        AhScreen::Catalog { overlay: None, .. }
        | AhScreen::History {
            return_to: HistoryReturn::Catalog,
        }
        | AhScreen::BidPrice { .. }
        | AhScreen::BidConfirm { .. } => {
            // Sibling tab stack, active leaf in gold.
            let children = menu_children(&state.browse_path)?;
            Some(DockView {
                title: AH_ROOT_TITLE.to_string(),
                rows: children.iter().map(|n| n.label().to_string()).collect(),
                cursor: None,
                active_tab: Some(state.browse_leaf),
                disabled: Vec::new(),
            })
        }
        // The Sell prompts keep the side menu drawn behind them.
        AhScreen::SellList { .. }
        | AhScreen::SellPrice { .. }
        | AhScreen::SellConfirm { .. }
        | AhScreen::FeeConfirm { .. }
        | AhScreen::PlaceConfirm { .. } => Some(root_tab(1)),
        // The Stop Sale question and a listing's price history show the root
        // with Sales Status lit, as the list does.
        AhScreen::SalesStatus { .. }
        | AhScreen::StopSaleConfirm { .. }
        | AhScreen::History {
            return_to: HistoryReturn::SalesStatus { .. },
        } => Some(root_tab(2)),
        // Which rows are dim depends on the listing and the zone, so
        // `frame_model` fills `disabled`.
        AhScreen::SaleMenu { cursor, .. } => Some(DockView {
            title: AH_ROOT_TITLE.to_string(),
            rows: vec![
                ITEM_MENU_PRICE_HISTORY.to_string(),
                ITEM_MENU_STOP_SALE.to_string(),
            ],
            cursor: Some(*cursor),
            active_tab: None,
            disabled: Vec::new(),
        }),
    }
}

/// The root rows with `row` lit and no cursor.
fn root_tab(row: usize) -> DockView {
    DockView {
        title: AH_ROOT_TITLE.to_string(),
        rows: vec![
            ROOT_BID.to_string(),
            ROOT_SELL.to_string(),
            ROOT_SALES_STATUS.to_string(),
        ],
        cursor: None,
        active_tab: Some(row),
        disabled: Vec::new(),
    }
}

/// The listing in Sales Status `slot`, if the slot holds one.
pub fn sale_in_slot(snap: &SceneSnapshot, slot: usize) -> Option<&kuluu_snapshot::AhSaleStatus> {
    snap.auction.sales_status.get(slot).and_then(Option::as_ref)
}

/// Whether a listing offers one item or a whole stack.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaleUnit {
    Single,
    Stack,
}

/// The reference offers a full stack as a stack and anything else as a
/// single item; the player never picks the unit (kuluu-next-zdd.48).
pub fn sale_unit(quantity: u32, stack_size: u32) -> SaleUnit {
    if stack_size > 1 && quantity == stack_size {
        SaleUnit::Stack
    } else {
        SaleUnit::Single
    }
}

/// A partial stack prints [`CHAT_PARTIAL_STACK`] when Price Set opens.
pub fn is_partial_stack(quantity: u32, stack_size: u32) -> bool {
    quantity > 1 && quantity < stack_size
}

/// Log mode of the pink refusal colour that [`CHAT_PARTIAL_STACK`] takes.
pub const PARTIAL_STACK_LOG_MODE: u8 = 123;

// ---------------------------------------------------------------------------
// Help bar
// ---------------------------------------------------------------------------

/// `(mode label, help text)` for the top bar. During an async op the help slot
/// carries the reference dot-spinner line; during a modal confirm it blanks.
/// The help bar's title and hint. `help_table` is the install's menu help
/// table, which supplies the category rows' lines.
pub fn help_bar_content(
    state: &AuctionScreenState,
    snap: &SceneSnapshot,
    inv: &AuctionSellInventory,
    help_table: Option<&MenuTextTable>,
) -> (String, String) {
    if let Some(busy) = snap.auction.busy {
        let text = match busy {
            kuluu_snapshot::AuctionBusy::Downloading => BUSY_DOWNLOADING,
            kuluu_snapshot::AuctionBusy::PlacingBid => BUSY_PLACING_BID,
        };
        return (
            mode_label(state).to_string(),
            format!("{BUSY_PREFIX}{text}{BUSY_SUFFIX}"),
        );
    }
    let hint = match &state.screen {
        AhScreen::Root { cursor } => match cursor {
            0 => HELP_BID.to_string(),
            1 => HELP_SELL.to_string(),
            _ => HELP_SALES_STATUS.to_string(),
        },
        AhScreen::Category { path, cursor } => menu_children(path)
            .and_then(|c| c.get(*cursor))
            .map(|node| category_help(path, node, help_table))
            .unwrap_or_default(),
        AhScreen::Catalog {
            overlay: Some(CatalogOverlay::ItemMenu { cursor }),
            ..
        } => match cursor {
            0 => HELP_ITEM_PRICE_HISTORY.to_string(),
            1 => HELP_ITEM_BID.to_string(),
            _ => state.item_menu_sort_help().to_string(),
        },
        AhScreen::Catalog {
            overlay: Some(CatalogOverlay::Sort { cursor }),
            ..
        } => state
            .browse_leaf_node()
            .map(|l| sort_rows(l.id))
            .and_then(|rows| rows.get(*cursor).map(|(_, _, help)| help.clone()))
            .unwrap_or_default(),
        AhScreen::Catalog { overlay: None, .. } => HELP_SELECT_ITEM.to_string(),
        AhScreen::History { .. } => HELP_HISTORY_TABLE.to_string(),
        AhScreen::BidPrice { .. } | AhScreen::SellPrice { .. } => HELP_PRICE_SET.to_string(),
        AhScreen::SellList { .. } => {
            let _ = inv;
            HELP_SELECT_ITEM.to_string()
        }
        AhScreen::SalesStatus { .. } => HELP_SELECT_ITEM.to_string(),
        AhScreen::SaleMenu { slot, cursor } => sale_in_slot(snap, *slot)
            .map(|sale| sale_menu_help(*cursor, sale, snap.zone_id).to_string())
            .unwrap_or_default(),
        AhScreen::StopSaleConfirm { .. } => String::new(),
        // The bar dims while a modal Yes/No has focus.
        AhScreen::FeeConfirm { .. }
        | AhScreen::PlaceConfirm { .. }
        | AhScreen::BidConfirm { .. } => String::new(),
        // The Sell/Cancel prompt explains its cursor row in the bar instead.
        AhScreen::SellConfirm { cursor, .. } => match cursor {
            YesNo::Yes => HELP_SELL_CONFIRM.to_string(),
            YesNo::No => HELP_SELL_CANCEL.to_string(),
        },
    };
    (mode_label(state).to_string(), hint)
}

pub fn mode_label(state: &AuctionScreenState) -> &'static str {
    match &state.screen {
        AhScreen::Root { .. } => "Auction",
        AhScreen::Category { path, .. } => {
            if path.is_empty() {
                "Auction"
            } else {
                menu_children(&path[..path.len() - 1])
                    .and_then(|parent| path.last().and_then(|&i| parent.get(i)))
                    .map(AhNode::title)
                    .unwrap_or("Auction")
            }
        }
        AhScreen::Catalog { overlay: None, .. } => "Bid",
        AhScreen::Catalog { .. } => "Auction",
        AhScreen::History {
            return_to: HistoryReturn::Catalog,
        } => "Price History",
        // A listing's price history keeps the Auction title.
        AhScreen::History {
            return_to: HistoryReturn::SalesStatus { .. },
        } => "Auction",
        AhScreen::BidPrice { .. } | AhScreen::SellPrice { .. } => "Price Set",
        // The reference titles both lists "Auction".
        AhScreen::SellList { .. }
        | AhScreen::SalesStatus { .. }
        | AhScreen::SaleMenu { .. }
        | AhScreen::StopSaleConfirm { .. } => "Auction",
        AhScreen::BidConfirm { .. } => "Auction",
        // The reference Sell prompts leave the mode label empty.
        AhScreen::SellConfirm { .. }
        | AhScreen::FeeConfirm { .. }
        | AhScreen::PlaceConfirm { .. } => "",
    }
}

// ---------------------------------------------------------------------------
// Chat echoes (AH results arrive as edge-triggered ViewerEvents)
// ---------------------------------------------------------------------------

#[derive(Resource, Debug, Default)]
pub struct AuctionEventCursor(pub u64);

pub fn auction_chat_echo_system(
    events: Res<EventLog>,
    mut cursor: ResMut<AuctionEventCursor>,
    screen: Res<AuctionScreenState>,
    mut toasts: MessageWriter<ToastEvent>,
) {
    use kuluu_snapshot::{ChatChannel, ChatLine, ViewerEvent};
    let total = events.pushed_total;
    let len = events.recent.len() as u64;
    let first_global = total - len;
    let start = cursor.0.max(first_global);
    let white = |text: String| ChatLine {
        spans: Vec::new(),
        channel: ChatChannel::System,
        sender: String::new(),
        text,
        server_ts: 0,
        local_seq: 0,
        stamp: String::new(),
        relation: None,
        result: None,
        battle: None,
    };
    for i in start..total {
        let ev = &events.recent[(i - first_global) as usize];
        match ev {
            ViewerEvent::AuctionBidResult {
                ok,
                item_no,
                price,
                quantity,
            } => {
                let name = item_wording(&screen, *item_no, *quantity > 1, false);
                let text = if *ok {
                    chat_bid_bought(&name, *price)
                } else {
                    chat_bid_failed(&name, *price)
                };
                toasts.write(ToastEvent {
                    line: item_named_line(text, &name),
                });
            }
            // The fee line printed when the fee prompt opened; the
            // placement adds only these four.
            ViewerEvent::AuctionSellResult { ok: true } => {
                toasts.write(ToastEvent {
                    line: white(CHAT_MERCH_PLACED.to_string()),
                });
                for line in CHAT_POLICY_LINES {
                    toasts.write(ToastEvent {
                        line: white(line.to_string()),
                    });
                }
            }
            // A refused LotIn, such as an eighth listing over the server's
            // limit.
            ViewerEvent::AuctionSellResult { ok: false } => {
                toasts.write(ToastEvent {
                    line: ChatLine {
                        channel: ChatChannel::GameMessage {
                            log_mode: Some(SELL_FAILED_LOG_MODE),
                        },
                        ..white(CHAT_SELL_FAILED.to_string())
                    },
                });
            }
            // The client answers these results with a table line, which the
            // session prints.
            ViewerEvent::AuctionSellRefused { result }
                if matches!(
                    *result,
                    AUCTION_RESULT_SALES_FULL | AUCTION_RESULT_UNAVAILABLE | AUCTION_RESULT_REFUSED
                ) => {}
            // 197 = auctionutils SellingItems reject; the partial-stack line is
            // the observed instance (other 197 causes render the same line —
            // provisional until more codes are captured).
            ViewerEvent::AuctionSellRefused { .. } => {
                toasts.write(ToastEvent {
                    line: white(CHAT_PARTIAL_STACK.to_string()),
                });
            }
            _ => {}
        }
    }
    cursor.0 = total;
}

/// A system line with `name` drawn in the item colour, the rest white, as the
/// reference draws bid results.
fn item_named_line(text: String, name: &str) -> kuluu_snapshot::ChatLine {
    use kuluu_snapshot::{ChatChannel, ChatLine, ChatSpan, ChatSpanKind};
    let spans = match text.split_once(name) {
        Some((before, after)) => vec![
            ChatSpan {
                text: before.to_string(),
                kind: ChatSpanKind::Text,
            },
            ChatSpan {
                text: name.to_string(),
                kind: ChatSpanKind::Item,
            },
            ChatSpan {
                text: after.to_string(),
                kind: ChatSpanKind::Text,
            },
        ],
        None => Vec::new(),
    };
    ChatLine {
        spans,
        channel: ChatChannel::System,
        text,
        ..Default::default()
    }
}

// ---------------------------------------------------------------------------
// Rendering
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    ListRowText(usize),
    /// The stack size on the row's icon.
    ListRowMark(usize),
    ListRowCount(usize),
    ListEmpty,
    HistHeader,
    /// The listing count at the right of the Price Set header.
    HistHeaderCount,
    HistRow(usize),
    HistRowPrice(usize),
    DetailName,
    DetailRow(usize),
    Spinner(SpinnerSlot),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum IconId {
    ListRow(usize),
    Detail,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FrameId {
    Dock,
    List,
    Hist,
    Detail,
    /// The item card the Sell list stands on the chat log.
    DetailAboveChat,
    GilBox,
    SpinnerBox,
    Confirm,
}

/// This screen's item detail badge row (kuluu-next-zdd.14.3).
#[derive(Component)]
pub(crate) struct AhDetailBadges;

/// The left stack of the auction window: list, price history, item detail
/// and price entry. The dock and the question are separate surfaces.
#[derive(Component)]
pub struct AuctionScreenRoot;

#[derive(Component)]
struct AhDockTitle;

/// The cursor bar of list row `n`.
#[derive(Component)]
struct AhRowBar(usize);

#[derive(Component)]
pub(crate) struct AhText(Role);

#[derive(Component)]
pub(crate) struct AhIcon(IconId);

#[derive(Component)]
pub(crate) struct AhFrame(FrameId);

/// The header line of the price-history panel.
#[derive(Component)]
struct AhHistHead;

/// Sale line `n` of the price-history panel.
#[derive(Component)]
struct AhHistLine(usize);

/// Mouse-interactive regions (hover moves the cursor, click activates).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AhRegion {
    Dock,
    List,
    Confirm,
}

#[derive(Component)]
pub struct AhHotRow {
    pub region: AhRegion,
    pub slot: usize,
}

#[derive(Message, Debug, Clone, Copy)]
pub struct AuctionRowActivated {
    pub region: AhRegion,
    pub slot: usize,
}

/// The reference gives the item list, the history box and the item card one width.
const LEFT_COL_W: style::Length = style::Length::points(DETAIL_WIDTH_PX);

pub fn spawn_auction_screen(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let placeholder = transparent_placeholder(&mut images);

    // Left stack: list / history / detail / price entry. The reference draws
    // no compass or clock while a list or history window is open, and draws
    // them at the Auction root, where only the side menu shows.
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            AuctionScreenRoot,
            RowBudget::new(CATALOG_ROWS, list_view::ROW_HEIGHT_PX),
            HudPlace::at(HudRegion::LeftStack),
            Node {
                width: LEFT_COL_W.val(),
                flex_direction: FlexDirection::Column,
                row_gap: pt(2.0),
                display: Display::None,
                ..default()
            },
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|col| {
            // Item list (catalog / sell / sales status).
            let (n, bg, bd) = list_view::scrolled_list_box_frame();
            col.spawn((
                AhFrame(FrameId::List),
                BudgetFrame,
                CoversCompassClock,
                n,
                bg,
                bd,
            ))
            .with_children(|p| {
                // The empty-list line stands over the slot rows, at the
                // second row, as the reference draws it.
                p.spawn((
                    AhText(Role::ListEmpty),
                    Text::new(""),
                    list_view::list_row_text_style(),
                    TextColor(STACK_ROW_NAME),
                    Node {
                        position_type: PositionType::Absolute,
                        top: pt(list_view::ROW_HEIGHT_PX),
                        left: Val::Percent(10.0),
                        ..default()
                    },
                ));
                list_box::spawn_rows(p, placeholder.clone());
            });

            // Price-history table.
            let (n, bg, bd) = menu_frame();
            col.spawn((AhFrame(FrameId::Hist), CoversCompassClock, n, bg, bd))
                .with_children(|p| {
                    // The Price Set header: category and item at the left,
                    // the listing count at the right.
                    p.spawn((
                        AhHistHead,
                        Node {
                            flex_direction: FlexDirection::Row,
                            justify_content: JustifyContent::SpaceBetween,
                            column_gap: pt(8.0),
                            ..default()
                        },
                    ))
                    .with_children(|h| {
                        spawn_text(h, Role::HistHeader, 13.0, theme::TITLE);
                        spawn_text(h, Role::HistHeaderCount, 13.0, theme::TITLE);
                    });
                    for i in 0..HISTORY_ROWS {
                        p.spawn((
                            AhHistLine(i),
                            Node {
                                flex_direction: FlexDirection::Row,
                                justify_content: JustifyContent::SpaceBetween,
                                align_items: AlignItems::Center,
                                column_gap: pt(8.0),
                                ..default()
                            },
                        ))
                        .with_children(|row| {
                            spawn_history_text(row, Role::HistRow(i));
                            spawn_history_text(row, Role::HistRowPrice(i));
                        });
                    }
                });

            // Item detail card below the list.
            let (n, bg, bd) = detail_columns_frame();
            col.spawn((AhFrame(FrameId::Detail), BudgetFixed(2.0), n, bg, bd))
                .with_children(|p| spawn_detail_card(p, placeholder.clone()));

            // Price entry bar: Current Gil box + digit spinner box.
            col.spawn(Node {
                flex_direction: FlexDirection::Row,
                column_gap: pt(6.0),
                ..default()
            })
            .with_children(|bar| {
                super::gil_panel::spawn_current_gil_marked(
                    bar,
                    Val::Auto,
                    0.0,
                    AhFrame(FrameId::GilBox),
                    (),
                    |_| {},
                );
                let (n, bg, bd) = menu_frame();
                bar.spawn((AhFrame(FrameId::SpinnerBox), n, bg, bd))
                    .with_children(|p| {
                        digit_spinner::spawn_price_set(p, |s| AhText(Role::Spinner(s)));
                    });
            });
        });

    // The Sell list's item card stands on the chat log at the left.
    let (n, bg, bd) = detail_columns_frame();
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            AhFrame(FrameId::DetailAboveChat),
            BudgetCard,
            CoversCompassClock,
            HudPlace::at(HudRegion::AboveChat),
            n,
            bg,
            bd,
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|p| spawn_detail_card(p, placeholder.clone()));

    // The dock: the menu list in the right column.
    let (list, mut n, bg, bd) = menu_list::frame();
    // The title stands above the frame.
    n.margin = UiRect::top(style::space::TITLE_PROTRUSION.val());
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            AhFrame(FrameId::Dock),
            HudPlace::at(HudRegion::RightMenus),
            list,
            n,
            bg,
            bd,
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|p| {
            crate::hud::chrome::spawn_title_row(p, |row| {
                style::spawn_title(row, AhDockTitle, "");
            });
            menu_list::spawn_slots(p, MAX_DOCK_ROWS, |row, slot| {
                row.insert(AhHotRow {
                    region: AhRegion::Dock,
                    slot,
                });
            });
        });

    // The question and its answers stand on the chat log, as the reference
    // Sell/Cancel and Yes/No boxes do. [`present_confirm`] shapes the frame.
    let (list, mut n, bg, bd) = menu_list::frame();
    n.margin = UiRect::bottom(style::space::GUTTER.val());
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            AhFrame(FrameId::Confirm),
            BudgetCard,
            UncutCard,
            HudPlace::at(HudRegion::AboveChat),
            list,
            n,
            bg,
            bd,
            menu_list::WrappedQuestion,
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|p| {
            menu_list::spawn_slots(p, YES_NO_LABELS.len(), |row, slot| {
                row.insert(AhHotRow {
                    region: AhRegion::Confirm,
                    slot,
                });
            });
        });
}

/// The contents of an item card. Both cards carry the same roles, so one
/// update fills whichever is shown.
fn spawn_detail_card(p: &mut ChildSpawnerCommands, placeholder: Handle<Image>) {
    let icon = (
        AhIcon(IconId::Detail),
        ImageNode::new(placeholder),
        KeptEmptyPlate::default(),
    );
    spawn_detail_columns(p, icon, |text| {
        spawn_title_row(text, TitleInset::CARD, AhDetailBadges, |title| {
            title.spawn(detail_card_text(AhText(Role::DetailName)));
        });
        for i in 0..style::DETAIL_ROWS_COMPACT {
            text.spawn((
                detail_body_text(AhText(Role::DetailRow(i))),
                TintedText::default(),
            ));
        }
    });
}

pub const CURRENT_GIL_LABEL: &str = "Current Gil";

fn spawn_text(p: &mut ChildSpawnerCommands, role: Role, size: f32, color: Color) {
    style::spawn_text(p, AhText(role), size, color);
}

/// A part of a sale line, or the line that says there are none, in the list text role. Its
/// line pitch is its size, which keeps the Price Set box near its ten-line height.
fn spawn_history_text(p: &mut ChildSpawnerCommands, role: Role) {
    p.spawn((
        AhText(role),
        Text::new(""),
        list_view::list_row_text_style(),
        bevy::text::LineHeight::Px(style::text_size::LIST.pt()),
        TextColor(INK),
        TextLayout::no_wrap(),
    ));
}

/// Everything `update_auction_screen` derives once per frame.
struct FrameModel {
    dock: Option<DockView>,
    list: ListModel,
    hist: Option<HistModel>,
    /// The item the card describes; `None` draws an empty card.
    detail: Option<u16>,
    /// The inventory instance the card describes, when the item has one.
    detail_slot: Option<(u8, u8)>,
    /// Where the card stands; `None` hides it. A screen that names a
    /// `detail` and no place gets the card below the list.
    card: Option<CardPlace>,
    /// The card shows an empty item slot and no text.
    empty_slot: bool,
    price: Option<PriceModel>,
    confirm: Option<ConfirmModel>,
}

/// Where the item card stands. The reference Sell list, with no prompt open,
/// puts it at the lower left above the chat. Every other screen keeps it
/// below the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CardPlace {
    BelowList,
    AboveChat,
}

#[derive(Default)]
struct ListModel {
    visible: bool,
    /// The list has the input focus. A list behind a menu or a question keeps
    /// its cursor row's colour and loses the bar and the pointer.
    focused: bool,
    empty_text: String,
    rows: Vec<ListRowModel>,
    page: list_box::AhListPage,
}

struct ListRowModel {
    item_no: u16,
    text: String,
    count: String,
    /// The stack size drawn on the icon of a Bid list stack row.
    stack_mark: Option<u16>,
    is_cursor: bool,
    muted: bool,
    /// A name colour that the cursor does not change. The reference keeps a
    /// Bid list row's colour (white, yellow or green single; pink stack) and a
    /// sale in progress green under the cursor.
    fixed_color: Option<Color>,
}

/// The price-history panel. It draws no "Price History" title: the History
/// screen names it in the mode label and Price Set does not name it at all.
struct HistModel {
    /// The Price Set header: `<Category> :  <Item>` at the left and the listing
    /// count at the right. The reference draws it only above sale rows, and
    /// the History screen never draws it.
    header: Option<(String, String)>,
    rows: Vec<AhSaleView>,
    /// The History screen keeps its ten lines with or without sales; Price Set
    /// takes only the lines it prints.
    full_box: bool,
}

/// The line of a full history box that says there are no sales: the second, as
/// in an empty item list.
const FULL_BOX_EMPTY_LINE: usize = 1;

impl HistModel {
    fn empty_line(&self) -> Option<usize> {
        let line = if self.full_box {
            FULL_BOX_EMPTY_LINE
        } else {
            0
        };
        self.rows.is_empty().then_some(line)
    }
}

struct PriceModel {
    spinner: DigitSpinner,
    /// The digit field closes under the bid question; Current Gil stays.
    field_open: bool,
}

struct ConfirmModel {
    text: String,
    cursor: YesNo,
    labels: [&'static str; 2],
}

const INK: Color = theme::LIST_TEXT;

/// The name colour of a Bid list stack row. The reference draws it pink with
/// and without the cursor.
const STACK_ROW_NAME: Color = Color::srgb_u8(255, 181, 211);

const YES_NO_LABELS: [&str; 2] = [CONFIRM_YES, CONFIRM_NO];

fn frame_model(
    state: &AuctionScreenState,
    snap: &SceneSnapshot,
    inv: &AuctionSellInventory,
    items: Option<&ffxi_dat::item_dat::ItemTable>,
) -> FrameModel {
    let busy_download = snap.auction.busy == Some(kuluu_snapshot::AuctionBusy::Downloading);
    let mut dock = dock_view(state);
    if let (
        Some(dock),
        AhScreen::Catalog {
            overlay: Some(CatalogOverlay::ItemMenu { .. }),
            ..
        },
    ) = (dock.as_mut(), &state.screen)
    {
        if !bid_available(state, snap) {
            dock.disabled.push(ITEM_MENU_BID_ROW);
        }
    }
    let mut model = FrameModel {
        dock,
        list: ListModel::default(),
        hist: None,
        detail: None,
        detail_slot: None,
        card: None,
        empty_slot: false,
        price: None,
        confirm: None,
    };

    match &state.screen {
        AhScreen::Root { .. } | AhScreen::Category { .. } => {}
        AhScreen::Catalog { cursor, overlay } => {
            if busy_download {
                return model;
            }
            if snap.auction.browse.is_some() {
                let rows = catalog_rows(state, snap);
                let start = state.item_top(*cursor, rows.len());
                model.list.visible = true;
                model.list.focused = overlay.is_none();
                model.list.page = list_box::AhListPage {
                    start,
                    total: rows.len(),
                };
                model.list.rows = rows
                    .iter()
                    .enumerate()
                    .skip(start)
                    .take(state.rows())
                    .map(|(idx, row)| ListRowModel {
                        item_no: row.item_id,
                        text: crate::hud::item_detail::list_name(items, row.item_id),
                        count: if row.listings > 0 {
                            format!("[{}]", row.listings)
                        } else {
                            String::new()
                        },
                        stack_mark: row
                            .stack
                            .then(|| crate::hud::item_detail::stack_size(items, row.item_id)),
                        is_cursor: idx == *cursor,
                        muted: false,
                        fixed_color: Some(if row.stack {
                            STACK_ROW_NAME
                        } else {
                            row.tone.color()
                        }),
                    })
                    .collect();
                model.detail = rows.get(*cursor).map(|row| row.item_id);
            }
        }
        AhScreen::History { .. } => {
            if busy_download {
                return model;
            }
            if let Some(h) = snap.auction.history.view() {
                model.hist = Some(HistModel {
                    header: None,
                    rows: h.sales.clone(),
                    full_box: true,
                });
                model.detail = Some(h.item_id);
            }
        }
        AhScreen::BidPrice {
            item_no, spinner, ..
        } => {
            model.detail = Some(*item_no);
            model.price = Some(PriceModel {
                spinner: spinner.clone(),
                field_open: true,
            });
        }
        AhScreen::BidConfirm {
            item_no,
            stack,
            spinner,
            cursor,
        } => {
            model.detail = Some(*item_no);
            model.price = Some(PriceModel {
                spinner: spinner.clone(),
                field_open: false,
            });
            model.confirm = Some(ConfirmModel {
                text: bid_confirm_text(
                    &definite_item_wording(state, *item_no, *stack),
                    spinner.value,
                ),
                cursor: *cursor,
                labels: YES_NO_LABELS,
            });
        }
        AhScreen::SellList { .. }
        | AhScreen::SellConfirm { .. }
        | AhScreen::FeeConfirm { .. }
        | AhScreen::PlaceConfirm { .. } => sell_list_model(&mut model, state, snap, inv, items),
        AhScreen::SellPrice {
            sell,
            stack,
            spinner,
        } => {
            model.hist = snap
                .auction
                .history
                .view()
                .map(|h| price_set_history(h, *stack, sell.quantity));
            model.price = Some(PriceModel {
                spinner: spinner.clone(),
                field_open: true,
            });
        }
        AhScreen::SalesStatus { cursor }
        | AhScreen::SaleMenu { slot: cursor, .. }
        | AhScreen::StopSaleConfirm { slot: cursor, .. } => {
            sales_status_model(&mut model, state, snap, *cursor)
        }
    }
    if model.card.is_none() && model.detail.is_some() {
        model.card = Some(CardPlace::BelowList);
    }
    model
}

/// The Sell list and the three Sell prompts drawn over it. Only the list
/// itself holds the cursor; the Sell/Cancel prompt keeps the picked row lit and
/// turns its name orange, and the fee and placement questions draw every row plain.
fn sell_list_model(
    model: &mut FrameModel,
    state: &AuctionScreenState,
    snap: &SceneSnapshot,
    inv: &AuctionSellInventory,
    items: Option<&ffxi_dat::item_dat::ItemTable>,
) {
    let (sel, lit) = match &state.screen {
        AhScreen::SellList { cursor } => (*cursor, true),
        AhScreen::SellConfirm { sell, .. } => (inv.row_of(sell), true),
        AhScreen::FeeConfirm { sell, .. } | AhScreen::PlaceConfirm { sell, .. } => {
            (inv.row_of(sell), false)
        }
        _ => return,
    };
    let focused = matches!(state.screen, AhScreen::SellList { .. });
    let sel = sel.min(inv.rows.len().saturating_sub(1));
    let answering = matches!(state.screen, AhScreen::SellConfirm { .. });
    let start = state.item_top(sel, inv.rows.len());
    model.list.visible = true;
    model.list.focused = focused;
    model.list.page = list_box::AhListPage {
        start,
        total: inv.rows.len(),
    };
    model.list.empty_text = if inv.rows.is_empty() {
        "(nothing sellable)".to_string()
    } else {
        String::new()
    };
    model.list.rows = inv
        .rows
        .iter()
        .enumerate()
        .skip(start)
        .take(state.rows())
        .map(|(idx, r)| ListRowModel {
            item_no: r.item_no,
            text: crate::hud::item_detail::list_name(items, r.item_no),
            count: String::new(),
            stack_mark: (r.quantity > 1).then(|| u16::try_from(r.quantity).unwrap_or(u16::MAX)),
            is_cursor: lit && idx == sel,
            muted: !r.sellable,
            fixed_color: (answering && idx == sel).then_some(theme::PICKED_NAME),
        })
        .collect();
    // The reference Sell/Cancel prompt draws no item card. The fee and
    // placement questions take the lower left, so the card moves below the
    // list there.
    let picked = inv.rows.get(sel).map(|r| r.item_no);
    let picked_slot = inv
        .rows
        .get(sel)
        .map(|r| (ffxi_proto::map::container::LOC_INVENTORY, r.inv_slot));
    match &state.screen {
        AhScreen::SellList { .. } => {
            model.detail = picked;
            model.detail_slot = picked_slot;
            model.card = Some(CardPlace::AboveChat);
        }
        AhScreen::SellConfirm { cursor, .. } => {
            // The question is in the help bar; the box holds only the rows.
            model.confirm = Some(ConfirmModel {
                text: String::new(),
                cursor: *cursor,
                labels: [SELL_CONFIRM_SELL, SELL_CONFIRM_CANCEL],
            });
        }
        AhScreen::FeeConfirm { sell, cursor, .. } => {
            model.detail = picked;
            model.detail_slot = picked_slot;
            if let Some(q) = snap.auction.fee_quote.as_ref() {
                let stack_qty = q.stack.then_some(sell.quantity).filter(|&n| n > 0);
                model.confirm = Some(ConfirmModel {
                    text: fee_confirm_text(stack_qty, q.fee),
                    cursor: *cursor,
                    labels: YES_NO_LABELS,
                });
            }
        }
        AhScreen::PlaceConfirm {
            sell,
            stack,
            price,
            cursor,
        } => {
            model.detail = picked;
            model.detail_slot = picked_slot;
            model.confirm = Some(ConfirmModel {
                text: place_confirm_text(&item_wording(state, sell.item_no, *stack, true), *price),
                cursor: *cursor,
                labels: YES_NO_LABELS,
            });
        }
        _ => {}
    }
}

/// Sales Status, a listing's side menu and the Stop Sale question. The list
/// keeps every slot row and the card below it, which holds only an empty item
/// slot for an empty listing slot; only the list screen itself shows the cursor
/// bar.
fn sales_status_model(
    model: &mut FrameModel,
    state: &AuctionScreenState,
    snap: &SceneSnapshot,
    cursor: usize,
) {
    let slots = &snap.auction.sales_status;
    let any = slots.iter().any(Option::is_some);
    model.list.visible = true;
    model.list.focused = matches!(state.screen, AhScreen::SalesStatus { .. });
    model.list.empty_text = if any {
        String::new()
    } else {
        SALES_STATUS_EMPTY.to_string()
    };
    let start = state.sales_top(cursor);
    model.list.page = list_box::AhListPage {
        start,
        total: slots.len(),
    };
    model.list.rows = slots
        .iter()
        .enumerate()
        .skip(start)
        .take(state.rows())
        .map(|(i, s)| match s {
            Some(s) => ListRowModel {
                item_no: s.item_no,
                text: crate::hud::menu::item_qty_label(&item_name(s.item_no), s.quantity as u32),
                count: format!("{} G", group_digits(s.price)),
                stack_mark: None,
                is_cursor: i == cursor,
                muted: false,
                // Green when the listing belongs to this zone's market, grey
                // when it does not.
                fixed_color: Some(if same_market(s, snap.zone_id) {
                    theme::GOOD
                } else {
                    theme::MUTED
                }),
            },
            None => ListRowModel {
                item_no: 0,
                text: String::new(),
                count: String::new(),
                stack_mark: None,
                is_cursor: i == cursor,
                muted: true,
                fixed_color: None,
            },
        })
        .collect();
    model.detail = sale_in_slot(snap, cursor).map(|s| s.item_no);
    model.card = Some(CardPlace::BelowList);
    model.empty_slot = model.detail.is_none();
    match &state.screen {
        AhScreen::SaleMenu { slot, .. } => {
            if let Some(dock) = model.dock.as_mut() {
                dock.disabled = match sale_in_slot(snap, *slot) {
                    Some(sale) => SaleMenuRows::of(sale, snap.zone_id).disabled(),
                    None => vec![SALE_MENU_PRICE_HISTORY, SALE_MENU_STOP_SALE],
                };
            }
        }
        AhScreen::StopSaleConfirm { cursor, .. } => {
            model.confirm = Some(ConfirmModel {
                text: STOP_SALE_QUESTION.to_string(),
                cursor: *cursor,
                labels: YES_NO_LABELS,
            });
        }
        _ => {}
    }
}

/// The Price Set history panel: the header and the sales, older first, when
/// the item has sales; otherwise only the empty line.
fn price_set_history(h: &kuluu_snapshot::AhHistoryView, stack: bool, quantity: u32) -> HistModel {
    let mut rows = h.sales.clone();
    rows.sort_by_key(|sale| sale.sell_date);
    HistModel {
        header: (!rows.is_empty()).then(|| sell_history_header(h, stack, quantity)),
        rows,
        full_box: false,
    }
}

/// Sell-side Price Set header: `<Category> :  <Item>` (with `[12]` when listing
/// a stack) and `[N]`, the open listings of that form. The reference showed
/// `[0]` for an item with no open listing; whether the count includes the
/// player's own listings is unobserved.
fn sell_history_header(
    h: &kuluu_snapshot::AhHistoryView,
    stack: bool,
    quantity: u32,
) -> (String, String) {
    let cat = category_label(h.category as u8).unwrap_or("");
    let mut name = format!("{cat} :  {}", item_name(h.item_id));
    if stack {
        name.push_str(&format!("  [{quantity}]"));
    }
    (name, format!("[{}]", h.open_listings))
}

/// What the Sort menu and the auction prompts read from an item's DAT record.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ItemFacts {
    /// Equip level, slots, races, jobs and superior level. A races mask of 0
    /// means all races to the Race filter.
    pub equip: EquipNeeds,
    /// The chat-log name ("rabbit hide"); empty when the DAT has none.
    pub log_name: String,
    /// The plural chat-log name ("bags of San d'Orian flour").
    pub log_plural: String,
    /// The log name's indefinite article, when the DAT records one.
    pub article: Option<LogArticle>,
    /// The item DAT flags; `None` when the DAT has no record.
    pub flags: Option<u16>,
    /// The item DAT type word; 0 when the DAT has no record.
    pub item_type: u8,
    /// The charges of a full item; 0 for an item without charges.
    pub max_charges: u8,
}

impl ItemFacts {
    pub fn from_static(item: &ffxi_dat::item_dat::ItemStatic) -> Self {
        ItemFacts {
            equip: EquipNeeds::from_dat(item),
            log_name: item.log_name.clone(),
            log_plural: item.log_name_plural.clone(),
            article: None,
            flags: Some(item.flags),
            item_type: item.item_type,
            max_charges: item.max_charges,
        }
    }

    pub fn usable_by_race(&self, race: u8) -> bool {
        const ALL_RACE_BITS: u16 = 0x01FE;
        let races = self.equip.races_mask;
        races == 0
            || races & ALL_RACE_BITS == ALL_RACE_BITS
            || (1..=8).contains(&race) && races & (1 << race) != 0
    }
}

/// The player's race id from their entity look, if known.
pub fn self_race(snap: &SceneSnapshot) -> Option<u8> {
    let id = snap.self_char_id?;
    snap.entities
        .iter()
        .find(|e| e.id == id)
        .and_then(|e| match e.look {
            Some(kuluu_snapshot::EntityLook::Equipped { race, .. }) => Some(race),
            _ => None,
        })
}

/// Catalog listings, in the search server's order, with the client-side Job
/// and Race narrows.
pub fn filtered_listings(
    state: &AuctionScreenState,
    snap: &SceneSnapshot,
) -> Vec<kuluu_snapshot::AhListingView> {
    let Some(browse) = snap.auction.browse.as_ref() else {
        return Vec::new();
    };
    let mut out = browse.listings.clone();
    if state.job_filter {
        let main_job = kuluu_render_core::snapshot::self_jobs(snap).map_or(0, |jobs| jobs.main);
        out.retain(|l| {
            main_job == 0
                || ffxi_vocab::equip_info::lookup(l.item_id)
                    .map(|info| ffxi_vocab::equip_info::fits_job(&info, main_job))
                    .unwrap_or(true)
        });
    }
    if state.race_filter {
        if let Some(race) = self_race(snap) {
            out.retain(|l| {
                state
                    .item_facts
                    .get(&l.item_id)
                    .is_none_or(|f| f.usable_by_race(race))
            });
        }
    }
    out
}

/// The chat-log wording the auction prompts and results use for an item: the
/// plural log name for a stack, else the singular log name, after its article
/// when `articled`. The reference asks "Place a slice of hare meat up on
/// auction" and "Place bags of San d'Orian flour up on auction"
/// (docs/auction-stack-observations-20261122.json). Falls back to the
/// menu name until the item DAT has been read.
pub fn item_wording(
    state: &AuctionScreenState,
    item_no: u16,
    stack: bool,
    articled: bool,
) -> String {
    let Some(facts) = state.item_facts.get(&item_no) else {
        return item_name(item_no);
    };
    let name = if stack {
        &facts.log_plural
    } else {
        &facts.log_name
    };
    if name.is_empty() {
        return item_name(item_no);
    }
    match facts.article.filter(|_| articled && !stack) {
        Some(article) => format!("{} {name}", article.word()),
        None => name.clone(),
    }
}

/// The wording that follows "the", where a paired item keeps its counter.
pub fn definite_item_wording(state: &AuctionScreenState, item_no: u16, stack: bool) -> String {
    let name = item_wording(state, item_no, stack, false);
    let counter = state
        .item_facts
        .get(&item_no)
        .and_then(|facts| facts.article)
        .filter(|_| !stack)
        .map_or("", LogArticle::counter);
    format!("{counter}{name}")
}

/// Fills `item_facts` for the listed and sellable items once the item DAT is
/// readable.
fn cache_listing_facts(
    state: Res<SceneState>,
    dat_root: Res<ItemDatRoot>,
    mut icon_cache: ResMut<ItemIconCache>,
    screen: Res<AuctionScreenState>,
    inv: Res<AuctionSellInventory>,
    mut commands: Commands,
) {
    if !screen.active {
        return;
    }
    let listed = state
        .snapshot
        .auction
        .browse
        .iter()
        .flat_map(|browse| browse.listings.iter().map(|l| l.item_id));
    let mut missing: Vec<u16> = listed
        .chain(inv.rows.iter().map(|row| row.item_no))
        .filter(|id| !screen.item_facts.contains_key(id))
        .collect();
    missing.sort_unstable();
    missing.dedup();
    if missing.is_empty() {
        return;
    }
    let Some(table) = icon_cache.table(&dat_root) else {
        return;
    };
    let facts: Vec<(u16, ItemFacts)> = missing
        .into_iter()
        .map(|id| {
            let facts = table
                .lookup(id)
                .map(|s| ItemFacts {
                    article: table.log_article(id),
                    ..ItemFacts::from_static(&s)
                })
                .unwrap_or_default();
            (id, facts)
        })
        .collect();
    commands.queue(move |world: &mut World| {
        if let Some(mut screen) = world.get_resource_mut::<AuctionScreenState>() {
            screen.item_facts.extend(facts);
        }
    });
}

/// The dock's rows. A tab of the open catalogue keeps the cursor colour
/// without the pointer.
fn dock_list(dock: &DockView) -> MenuList {
    MenuList {
        question: None,
        rows: dock
            .rows
            .iter()
            .enumerate()
            .map(|(index, label)| MenuListRow {
                enabled: !dock.disabled.contains(&index),
                ..MenuListRow::pill(label)
            })
            .collect(),
        cursor: dock.cursor.or(dock.active_tab),
        focused: dock.cursor.is_some(),
    }
}

fn confirm_list(confirm: &ConfirmModel) -> MenuList {
    MenuList {
        question: (!confirm.text.is_empty()).then(|| confirm.text.clone()),
        rows: confirm.labels.into_iter().map(MenuListRow::pill).collect(),
        cursor: Some(match confirm.cursor {
            YesNo::Yes => 0,
            YesNo::No => 1,
        }),
        focused: true,
    }
}

/// Shows the Confirm frame. A question takes the shared question box in the
/// list column, which keeps it clear of the compass and clock; the Sell/Cancel
/// rows alone keep the narrow list frame at the margin.
fn present_confirm(node: &mut Mut<Node>, list: &mut Mut<MenuList>, want: Option<MenuList>) {
    let Some(want) = want else {
        menu_list::present(node, list, None);
        return;
    };
    let asks = want.question.is_some();
    let mut shaped = Node::clone(node);
    let width = if asks {
        menu_list::shape_column_question_box(&mut shaped);
        menu_list::QUESTION_BOX_WIDTH
    } else {
        let plain = Node::default();
        shaped.width = plain.width;
        shaped.min_height = plain.min_height;
        shaped.align_content = plain.align_content;
        shaped.margin.left = plain.margin.left;
        style::space::PANEL_WIDTH
    };
    shaped.min_width = width.val();
    node.set_if_neq(shaped);
    menu_list::present_with_min_width(node, list, Some(want), width.val());
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn update_auction_screen(
    state: Res<SceneState>,
    screen: Res<AuctionScreenState>,
    inv: Res<AuctionSellInventory>,
    dat_root: Res<ItemDatRoot>,
    mut icon_cache: ResMut<ItemIconCache>,
    mut images: ResMut<Assets<Image>>,
    mut badges_q: Query<&mut DetailBadges, With<AhDetailBadges>>,
    mut root_q: Query<
        &mut Node,
        (
            With<AuctionScreenRoot>,
            Without<AhText>,
            Without<AhIcon>,
            Without<AhFrame>,
        ),
    >,
    mut text_q: Query<
        (
            &AhText,
            &mut Text,
            Option<&mut TintedText>,
            &mut TextColor,
            &mut BackgroundColor,
            &mut Node,
        ),
        (
            Without<AuctionScreenRoot>,
            Without<AhIcon>,
            Without<AhFrame>,
        ),
    >,
    mut icon_q: Query<
        (
            &AhIcon,
            &mut Node,
            &mut ImageNode,
            Option<&mut KeptEmptyPlate>,
        ),
        (
            Without<AuctionScreenRoot>,
            Without<AhText>,
            Without<AhFrame>,
        ),
    >,
    mut frame_q: Query<
        (&AhFrame, &mut Node, Option<&mut MenuList>),
        (Without<AuctionScreenRoot>, Without<AhText>, Without<AhIcon>),
    >,
    mut title_q: Query<&mut Text, (With<AhDockTitle>, Without<AhText>)>,
    mut bars: Query<(&AhRowBar, &mut Visibility)>,
    mut field_q: Query<(&AhText, &mut BackgroundColor), Without<Text>>,
    mut page: ResMut<list_box::AhListPage>,
) {
    let Ok(mut root_node) = root_q.single_mut() else {
        return;
    };
    let want = if screen.active {
        Display::Flex
    } else {
        Display::None
    };
    if root_node.display != want {
        root_node.display = want;
    }
    // The dock and the question are surfaces of their own, so a closed
    // window hides them and clears their pointers here.
    let items = icon_cache.table(&dat_root);
    let model = screen
        .active
        .then(|| frame_model(&screen, &state.snapshot, &inv, items.as_deref()));
    for (tag, mut node, list) in frame_q.iter_mut() {
        let model = model.as_ref();
        if let Some(mut list) = list {
            let want = model.and_then(|model| match tag.0 {
                FrameId::Dock => model.dock.as_ref().map(dock_list),
                _ => model.confirm.as_ref().map(confirm_list),
            });
            if tag.0 == FrameId::Confirm {
                present_confirm(&mut node, &mut list, want);
            } else {
                menu_list::present(&mut node, &mut list, want);
            }
            continue;
        }
        let visible = model.is_some_and(|model| match tag.0 {
            FrameId::List => model.list.visible,
            FrameId::Hist => model.hist.is_some(),
            FrameId::Detail => model.card == Some(CardPlace::BelowList),
            FrameId::DetailAboveChat => model.card == Some(CardPlace::AboveChat),
            FrameId::GilBox => model.price.is_some(),
            FrameId::SpinnerBox => model.price.as_ref().is_some_and(|p| p.field_open),
            FrameId::Dock | FrameId::Confirm => false,
        });
        let want = if visible {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != want {
            node.display = want;
        }
    }
    let Some(model) = model else {
        return;
    };
    let snap = &state.snapshot;
    page.set_if_neq(model.list.page);

    let (detail_name, detail_rows) = if model.empty_slot {
        Default::default()
    } else {
        item_ui::focus_detail(
            model.detail,
            item_ui::ItemInstance::from_slot(model.detail_slot),
            snap,
            &dat_root,
            &mut icon_cache,
        )
    };
    let badge_input = item_ui::with_slot(
        item_ui::badge_input(model.detail, &dat_root, &mut icon_cache),
        model.detail_slot,
        snap,
    );
    for mut badges in &mut badges_q {
        if badges.input != badge_input {
            badges.input = badge_input;
        }
    }

    let dock_title = model
        .dock
        .as_ref()
        .map(|dock| dock.title.as_str())
        .unwrap_or_default();
    for mut title in &mut title_q {
        if title.0 != dock_title {
            title.0 = dock_title.into();
        }
    }
    for (bar, mut visibility) in &mut bars {
        let on_cursor = model.list.rows.get(bar.0).is_some_and(|row| row.is_cursor);
        let want = if model.list.focused && on_cursor {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *visibility != want {
            *visibility = want;
        }
    }

    // Texts.
    for (tag, mut text, mut tinted, mut color, mut bg, mut node) in text_q.iter_mut() {
        let (want, want_color, want_bg) = text_value(tag.0, &model, &detail_name, &detail_rows);
        // Marks a screen does not draw take no room.
        if matches!(
            tag.0,
            Role::ListRowMark(_)
                | Role::DetailRow(_)
                | Role::Spinner(SpinnerSlot::Plus | SpinnerSlot::Minus | SpinnerSlot::Floor)
        ) {
            let display = if want.is_empty() {
                Display::None
            } else {
                Display::Flex
            };
            if node.display != display {
                node.display = display;
            }
        }
        write_game_text(&mut text, tinted.as_mut(), want);
        if color.0 != want_color {
            color.0 = want_color;
        }
        if bg.0 != want_bg {
            bg.0 = want_bg;
        }
    }

    // Icons.
    for (tag, mut node, mut image, kept) in icon_q.iter_mut() {
        if let Some(mut kept) = kept {
            kept.set_if_neq(KeptEmptyPlate(model.empty_slot));
        }
        let item_no = match tag.0 {
            IconId::ListRow(i) => model
                .list
                .rows
                .get(i)
                .map(|r| r.item_no)
                .filter(|&n| n != 0),
            IconId::Detail => model.detail,
        };
        let handle = item_no.and_then(|no| icon_cache.ensure(no, &dat_root, &mut images));
        list_view::set_slot_icon(&mut node, &mut image, handle);
    }

    // The Price Set digit field.
    for (tag, mut bg) in &mut field_q {
        let Role::Spinner(slot) = tag.0 else {
            continue;
        };
        let want = model.price.as_ref().map_or(Color::NONE, |p| {
            digit_spinner::slot_style(&p.spinner, slot, SpinnerUnit::Gil).2
        });
        if bg.0 != want {
            bg.0 = want;
        }
    }
}

/// Gives the History screen's sale lines the height of item list rows, so the
/// box keeps the list's size whatever the sale count.
fn size_history_lines(
    screen: Res<AuctionScreenState>,
    state: Res<SceneState>,
    mut heads: Query<&mut Node, (With<AhHistHead>, Without<AhHistLine>)>,
    mut lines: Query<(&AhHistLine, &mut Node)>,
    mut frames: Query<(&AhFrame, &mut Node), (Without<AhHistLine>, Without<AhHistHead>)>,
) {
    let full_box = matches!(screen.screen, AhScreen::History { .. });
    // The History box keeps the list box's size; the Price Set history is a
    // panel.
    let (padding, row_gap) = if full_box {
        (list_view::list_box_padding(), pt(0.0))
    } else {
        let (panel, ..) = menu_frame();
        (panel.padding, panel.row_gap)
    };
    for (frame, mut node) in &mut frames {
        if frame.0 == FrameId::Hist && (node.padding != padding || node.row_gap != row_gap) {
            node.padding = padding;
            node.row_gap = row_gap;
        }
    }
    let no_sales = state
        .snapshot
        .auction
        .history
        .view()
        .is_some_and(|h| h.sales.is_empty());
    for mut node in &mut heads {
        let display = if full_box {
            Display::None
        } else {
            Display::Flex
        };
        if node.display != display {
            node.display = display;
        }
    }
    for (line, mut node) in &mut lines {
        let height = if full_box {
            pt(list_view::ROW_HEIGHT_PX)
        } else {
            Val::Auto
        };
        // The empty list's line stands a tenth of the box in; so does this one.
        let indent = if full_box && no_sales && line.0 == FULL_BOX_EMPTY_LINE {
            UiRect::left(Val::Percent(10.0))
        } else {
            UiRect::ZERO
        };
        if node.height != height || node.padding != indent {
            node.height = height;
            node.padding = indent;
        }
    }
}

fn text_value(
    role: Role,
    model: &FrameModel,
    detail_name: &str,
    detail_rows: &[String],
) -> (String, Color, Color) {
    let plain = |s: String, c: Color| (s, c, Color::NONE);
    match role {
        Role::ListRowText(i) => match model.list.rows.get(i) {
            Some(r) => plain(
                r.text.clone(),
                r.fixed_color
                    .unwrap_or_else(|| list_view::row_color(!r.muted)),
            ),
            None => plain(String::new(), INK),
        },
        Role::ListRowMark(i) => plain(
            model
                .list
                .rows
                .get(i)
                .and_then(|r| r.stack_mark)
                .map(|n| n.to_string())
                .unwrap_or_default(),
            theme::TEXT,
        ),
        Role::ListRowCount(i) => match model.list.rows.get(i) {
            Some(r) => plain(r.count.clone(), theme::TEXT),
            None => plain(String::new(), theme::TEXT),
        },
        // The reference draws an empty list's line in the refusal pink.
        Role::ListEmpty => plain(model.list.empty_text.clone(), STACK_ROW_NAME),
        // An item with no sales.
        Role::HistRow(i) if model.hist.as_ref().and_then(HistModel::empty_line) == Some(i) => {
            plain(HISTORY_EMPTY.to_string(), STACK_ROW_NAME)
        }
        Role::HistHeader | Role::HistHeaderCount => plain(
            model
                .hist
                .as_ref()
                .and_then(|h| h.header.as_ref())
                .map(|(name, count)| match role {
                    Role::HistHeader => name.clone(),
                    _ => count.clone(),
                })
                .unwrap_or_default(),
            theme::TITLE,
        ),
        Role::HistRow(i) => plain(
            model
                .hist
                .as_ref()
                .and_then(|h| h.rows.get(i))
                .map(history_row_text)
                .unwrap_or_default(),
            INK,
        ),
        Role::HistRowPrice(i) => plain(
            model
                .hist
                .as_ref()
                .and_then(|h| h.rows.get(i))
                .map(|s| format!("{} G", group_digits(s.price)))
                .unwrap_or_default(),
            INK,
        ),
        Role::DetailName => plain(detail_name.to_string(), INK),
        Role::DetailRow(i) => plain(detail_rows.get(i).cloned().unwrap_or_default(), INK),
        Role::Spinner(slot) => match model.price.as_ref() {
            Some(p) => digit_spinner::slot_style(&p.spinner, slot, SpinnerUnit::Gil),
            None => (String::new(), theme::TEXT, Color::NONE),
        },
    }
}

// ---------------------------------------------------------------------------
// Mouse
// ---------------------------------------------------------------------------

/// Hover moves the cursor of whichever region the row belongs to.
pub fn auction_mouse_hover_system(
    mut screen: ResMut<AuctionScreenState>,
    inv: Res<AuctionSellInventory>,
    state: Res<SceneState>,
    mut hover: ListHover,
    rows: Query<(Entity, &Hovered, &AhHotRow)>,
) {
    let pointed = hover.take(rows.iter().map(|(row, hovered, _)| (row, hovered.0)));
    if !screen.active {
        return;
    }
    if let Some((_, _, row)) = pointed.and_then(|row| rows.get(row).ok()) {
        apply_hover(
            &mut screen,
            &state.snapshot,
            inv.rows.len(),
            row.region,
            row.slot,
        );
    }
}

/// Drop the cursor on `(region, slot)` — shared by mouse hover and the
/// click-to-activate path (a click selects the row it lands on, then confirms).
pub fn apply_hover(
    screen: &mut AuctionScreenState,
    snap: &SceneSnapshot,
    inv_len: usize,
    region: AhRegion,
    slot: usize,
) {
    let row = AhHotRow { region, slot };
    let row = &row;
    let catalog_len = catalog_rows(screen, snap).len();
    let item_top = match screen.screen {
        AhScreen::Catalog { cursor, .. } => screen.item_top(cursor, catalog_len),
        AhScreen::SellList { cursor } => screen.item_top(cursor, inv_len),
        _ => 0,
    };
    let sales_top = match screen.screen {
        AhScreen::SalesStatus { cursor } => screen.sales_top(cursor),
        _ => 0,
    };
    let sort_len = screen
        .browse_leaf_node()
        .map(|l| sort_rows(l.id).len())
        .unwrap_or(0);
    match (row.region, &mut screen.screen) {
        (AhRegion::Dock, AhScreen::Root { cursor }) if row.slot < 3 => *cursor = row.slot,
        (AhRegion::Dock, AhScreen::Category { path, cursor }) => {
            if menu_children(path).is_some_and(|c| row.slot < c.len()) {
                *cursor = row.slot;
            }
        }
        (
            AhRegion::Dock,
            AhScreen::Catalog {
                overlay: Some(CatalogOverlay::ItemMenu { cursor }),
                ..
            },
        ) if row.slot < 3 => *cursor = row.slot,
        (
            AhRegion::Dock,
            AhScreen::Catalog {
                overlay: Some(CatalogOverlay::Sort { cursor }),
                ..
            },
        ) if row.slot < sort_len => *cursor = row.slot,
        (
            AhRegion::List,
            AhScreen::Catalog {
                cursor,
                overlay: None,
            },
        ) => {
            if item_top + row.slot < catalog_len {
                *cursor = item_top + row.slot;
            }
        }
        (AhRegion::List, AhScreen::SellList { cursor }) => {
            if item_top + row.slot < inv_len {
                *cursor = item_top + row.slot;
            }
        }
        (AhRegion::List, AhScreen::SalesStatus { cursor })
            if sales_top + row.slot < SALES_SLOTS =>
        {
            *cursor = sales_top + row.slot
        }
        (AhRegion::Dock, AhScreen::SaleMenu { cursor, .. }) if row.slot < SALE_MENU_LEN => {
            *cursor = row.slot
        }
        (AhRegion::Confirm, AhScreen::FeeConfirm { cursor, .. })
        | (AhRegion::Confirm, AhScreen::BidConfirm { cursor, .. })
        | (AhRegion::Confirm, AhScreen::SellConfirm { cursor, .. })
        | (AhRegion::Confirm, AhScreen::PlaceConfirm { cursor, .. })
        | (AhRegion::Confirm, AhScreen::StopSaleConfirm { cursor, .. }) => {
            *cursor = if row.slot == 0 { YesNo::Yes } else { YesNo::No };
        }
        _ => {}
    }
}

/// Click activates a row (the client confirms it exactly like Enter).
pub fn auction_mouse_click_system(
    screen: Res<AuctionScreenState>,
    rows: Query<&AhHotRow>,
    mut out: MessageWriter<AuctionRowActivated>,
    mut releases: MessageReader<PointerRelease>,
    parents: Query<&ChildOf>,
) {
    let pressed_rows = super::primary_released_rows(&mut releases, &rows, &parents);
    if !screen.active {
        return;
    }
    for row in pressed_rows {
        {
            out.write(AuctionRowActivated {
                region: row.region,
                slot: row.slot,
            });
        }
    }
}

#[cfg(test)]
#[path = "auction/tests.rs"]
mod tests;
