//! Charged items that the Sell list refuses because they are not full
//! (docs/charts/chat-client-side-lines.md#auction-house-result-lines).

use super::ItemFacts;

/// Printed on Enter on a charged item that is not full (error table entry 176).
pub const CHAT_DEPLETED_ITEM: &str = "Partially depleted items cannot be put up for auction.";

/// Whether charges of a charged item are spent. The reference reads two flag
/// bits of the extdata, which the server sets while the count is below the
/// maximum (vendor/server/src/map/packets/s2c/0x020_item_attr.cpp).
pub(super) fn charges_spent(facts: Option<&ItemFacts>, remaining: Option<u8>) -> bool {
    let max = facts.map_or(0, |facts| facts.max_charges);
    remaining.is_some_and(|charges| charges < max)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only an item with the charged header has a charge count.
    #[test]
    fn a_charged_item_is_depleted_below_its_maximum() {
        for (max_charges, remaining, spent) in [
            (1, Some(0), true),
            (10, Some(9), true),
            (10, Some(10), false),
            (10, None, false),
            (0, Some(0), false),
        ] {
            let facts = ItemFacts {
                max_charges,
                ..Default::default()
            };
            assert_eq!(
                charges_spent(Some(&facts), remaining),
                spent,
                "{max_charges} {remaining:?}"
            );
        }
    }
}
