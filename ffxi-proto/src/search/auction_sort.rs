//! The auction list request's sort parameters.

// vendor/server/src/search/data_loader.h AuctionParam — the sort ids. The server orders the list
// by each in turn, so the first one sent is the main order.
pub const SORT_LEVEL_DESC: u32 = 2;
pub const SORT_DAMAGE_DESC: u32 = 5;
pub const SORT_DELAY: u32 = 6;
pub const SORT_DEFENSE_DESC: u32 = 7;
pub const SORT_RESISTANCE_DESC: u32 = 8;
pub const SORT_NAME: u32 = 9;

// vendor/server/src/search/search_handler.cpp SearchHandler::HandleAuctionHouseRequest — bit 1 of
// the word after a sort id asks for that id highest first.
pub const AH_LIST_PARAM_DESCENDING: u32 = 0x2;

/// The word sent after a sort id. The reference asked for Level, Damage, Defense and Resistance
/// highest first, and for Delay and name lowest first.
pub(super) fn sort_flags(sort: u32) -> u32 {
    match sort {
        SORT_LEVEL_DESC | SORT_DAMAGE_DESC | SORT_DEFENSE_DESC | SORT_RESISTANCE_DESC => {
            AH_LIST_PARAM_DESCENDING
        }
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_sort_goes_out_in_the_direction_the_reference_asked_for() {
        for sort in [
            SORT_LEVEL_DESC,
            SORT_DAMAGE_DESC,
            SORT_DEFENSE_DESC,
            SORT_RESISTANCE_DESC,
        ] {
            assert_eq!(sort_flags(sort), AH_LIST_PARAM_DESCENDING);
        }
        assert_eq!(sort_flags(SORT_DELAY), 0);
        assert_eq!(sort_flags(SORT_NAME), 0);
    }
}
