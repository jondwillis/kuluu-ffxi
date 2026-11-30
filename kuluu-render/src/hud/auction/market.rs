//! Which auction market the current zone belongs to, and what a Sales Status
//! listing may do there.
//!
//! The reference client reads the listing's market number from the s2c 0x04C
//! sale-status parcel (`AhSaleStatus::market_no`) and compares it, by exact
//! equality, with a market number it looks up from the current zone id. The
//! auction counter and the way the menu was opened take no part. The full
//! observation, its identity and its limits are in `docs/auction-market-rule.md`.

use kuluu_snapshot::AhSaleStatus;

/// Zones the reference executable maps to market [`TABLE_MARKET`]; every other
/// zone maps to market 0.
///
/// Read from the client's fixed zone table in the pinned November reference
/// (`reference/xi-on-anything` 4cb22de1, game 30261102_0). It is an
/// interoperability table, encoded here directly.
pub const MARKET_ZONES: [u16; 26] = [
    26, 48, 50, 53, 80, 87, 94, 230, 231, 232, 234, 235, 236, 238, 239, 240, 241, 243, 244, 245,
    246, 247, 250, 252, 256, 257,
];

/// The market number of every zone in [`MARKET_ZONES`]. No other non-zero
/// value appears in the reference table.
pub const TABLE_MARKET: u32 = 4;

/// The market of `zone`; an unknown zone counts as a zone outside the table.
pub fn zone_market(zone: Option<u16>) -> u32 {
    match zone {
        Some(zone) if MARKET_ZONES.contains(&zone) => TABLE_MARKET,
        _ => 0,
    }
}

/// Whether the listing belongs to the current zone's market. This also picks
/// the Sales Status row colour: green when it does, grey when it does not.
pub fn same_market(sale: &AhSaleStatus, zone: Option<u16>) -> bool {
    sale.market_no == zone_market(zone)
}

/// Whether the side menu opens for the listing. The reference opens it only
/// for a listing that is on sale.
pub fn sale_menu_opens(sale: &AhSaleStatus) -> bool {
    sale.stat == ffxi_proto::decode::AUCTION_SALE_STAT_LISTED
}

/// Which rows of a listing's side menu answer Enter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SaleMenuRows {
    pub price_history: bool,
    pub stop_sale: bool,
}

impl SaleMenuRows {
    /// Both rows follow the market comparison. Stop Sale also needs a listing
    /// that is on sale.
    pub fn of(sale: &AhSaleStatus, zone: Option<u16>) -> Self {
        let here = same_market(sale, zone);
        Self {
            price_history: here,
            stop_sale: here && sale_menu_opens(sale),
        }
    }

    pub fn enabled(self, row: usize) -> bool {
        match row {
            SALE_MENU_PRICE_HISTORY => self.price_history,
            SALE_MENU_STOP_SALE => self.stop_sale,
            _ => false,
        }
    }

    /// Rows drawn dim.
    pub fn disabled(self) -> Vec<usize> {
        [SALE_MENU_PRICE_HISTORY, SALE_MENU_STOP_SALE]
            .into_iter()
            .filter(|&row| !self.enabled(row))
            .collect()
    }
}

pub const SALE_MENU_PRICE_HISTORY: usize = 0;
pub const SALE_MENU_STOP_SALE: usize = 1;
pub const SALE_MENU_LEN: usize = 2;

pub const ITEM_MENU_STOP_SALE: &str = "Stop Sale";
pub const HELP_STOP_SALE: &str =
    "Merchandise currently on auction. Press the confirm button to remove from auction.";
pub const HELP_STOP_SALE_ELSEWHERE: &str =
    "This merchandise is on auction in another country and cannot be removed from auction here.";
/// The Stop Sale question. It names no item.
pub const STOP_SALE_QUESTION: &str = "Remove merchandise from auction?";

/// The help bar text for side-menu `row`. Price History keeps its help when
/// it is dim; only Stop Sale explains the refusal.
pub fn sale_menu_help(row: usize, sale: &AhSaleStatus, zone: Option<u16>) -> &'static str {
    match row {
        SALE_MENU_PRICE_HISTORY => super::HELP_ITEM_PRICE_HISTORY,
        _ if same_market(sale, zone) => HELP_STOP_SALE,
        _ => HELP_STOP_SALE_ELSEWHERE,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listing(stat: u8, market_no: u32) -> AhSaleStatus {
        AhSaleStatus {
            stat,
            item_no: 4148,
            quantity: 1,
            price: 5,
            market_no,
            timestamp: 0,
        }
    }

    const LISTED: u8 = ffxi_proto::decode::AUCTION_SALE_STAT_LISTED;
    const SOUTHERN_SANDORIA: u16 = 230;
    const LA_THEINE: u16 = 102;
    const WEST_RONFAURE: u16 = 100;

    #[test]
    fn table_zones_are_market_four_and_every_other_zone_is_zero() {
        for zone in MARKET_ZONES {
            assert_eq!(zone_market(Some(zone)), TABLE_MARKET, "zone {zone}");
        }
        for zone in [
            0, 25, 27, 100, 102, 229, 233, 237, 242, 248, 249, 251, 253, 255, 258,
        ] {
            assert_eq!(zone_market(Some(zone)), 0, "zone {zone}");
        }
        assert_eq!(zone_market(None), 0);
    }

    /// The two live routes: a market-4 listing in Southern San d'Oria and in
    /// La Theine Plateau.
    #[test]
    fn both_rows_follow_the_market_and_stop_sale_also_needs_a_listing_on_sale() {
        let sale = listing(LISTED, 4);
        let here = SaleMenuRows::of(&sale, Some(SOUTHERN_SANDORIA));
        assert_eq!(
            here,
            SaleMenuRows {
                price_history: true,
                stop_sale: true
            }
        );
        assert!(here.disabled().is_empty());
        for zone in [LA_THEINE, WEST_RONFAURE] {
            let away = SaleMenuRows::of(&sale, Some(zone));
            assert_eq!(
                away.disabled(),
                [SALE_MENU_PRICE_HISTORY, SALE_MENU_STOP_SALE]
            );
        }
        let sold = SaleMenuRows::of(&listing(LISTED + 1, 4), Some(SOUTHERN_SANDORIA));
        assert!(sold.price_history && !sold.stop_sale);
        assert!(!sale_menu_opens(&listing(LISTED + 1, 4)));
    }

    /// Exact equality: a market-0 listing outside the table matches, and any
    /// market the table never yields never does.
    #[test]
    fn the_comparison_is_exact_equality() {
        assert!(same_market(&listing(LISTED, 0), Some(LA_THEINE)));
        assert!(!same_market(&listing(LISTED, 0), Some(SOUTHERN_SANDORIA)));
        assert!(!same_market(&listing(LISTED, 3), Some(SOUTHERN_SANDORIA)));
    }

    #[test]
    fn stop_sale_help_explains_a_listing_of_another_market() {
        let sale = listing(LISTED, 4);
        assert_eq!(
            sale_menu_help(SALE_MENU_STOP_SALE, &sale, Some(SOUTHERN_SANDORIA)),
            HELP_STOP_SALE
        );
        assert_eq!(
            sale_menu_help(SALE_MENU_STOP_SALE, &sale, Some(LA_THEINE)),
            HELP_STOP_SALE_ELSEWHERE
        );
        for zone in [SOUTHERN_SANDORIA, LA_THEINE] {
            assert_eq!(
                sale_menu_help(SALE_MENU_PRICE_HISTORY, &sale, Some(zone)),
                "View recent sales data for this merchandise."
            );
        }
    }
}
