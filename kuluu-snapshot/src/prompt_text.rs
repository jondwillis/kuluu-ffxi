//! Player-visible sentences that more than one crate shows.
//!
//! Each sentence has one definition here. Presentation crates re-export or
//! format these constants instead of repeating the literal.

/// Help-bar line for an item list, as read from the reference menu help.
pub const SELECT_AN_ITEM: &str = "Select an item.";

/// Refusal shown when a trade or command target is too far away.
pub const TARGET_OUT_OF_RANGE: &str = "Target out of range.";

#[cfg(test)]
mod tests {
    use crate::EntityKind;

    #[test]
    fn every_entity_kind_has_a_tag() {
        for kind in [
            EntityKind::Pc,
            EntityKind::Npc,
            EntityKind::Mob,
            EntityKind::Pet,
            EntityKind::Other,
        ] {
            assert!(!kind.tag().is_empty());
        }
    }
}
