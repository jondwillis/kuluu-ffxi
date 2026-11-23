//! The area line: the reference prints `=== Area: Bastok Markets ===` as the
//! first log line after login and after each zone change. Entry to the Mog
//! House, from the town or by login, prints `=== Area: Mog House 1F ===`; a
//! floor change prints the line for the floor entered (bead
//! kuluu-next-f6s0.24.7, paired trial on game 30261102_0).

use std::sync::Arc;

use ffxi_dat::archive::DatRoot;

use crate::state::{ChatChannel, ChatLine};

/// The name the area-name table gives a zone it does not name.
const UNNAMED: &str = "none";

/// Full area names by zone id, read once from the install.
#[derive(Default)]
pub(crate) struct AreaNames(Vec<String>);

impl AreaNames {
    pub(crate) fn open(root: Option<&Arc<DatRoot>>) -> Self {
        let Some(root) = root else {
            return Self::default();
        };
        match ffxi_dat::zone_short_names::read_zone_names(root) {
            Some(names) => Self(names),
            None => {
                tracing::warn!("area-name table unavailable; area lines use fallback zone names");
                Self::default()
            }
        }
    }

    /// The area name for `zone_id`: the install's table, else the zone table.
    pub(crate) fn name(&self, zone_id: u16) -> Option<String> {
        self.0
            .get(zone_id as usize)
            .filter(|name| zone_id != 0 && !name.is_empty() && name.as_str() != UNNAMED)
            .cloned()
            .or_else(|| ffxi_zone::zone_name(zone_id).map(|name| name.replace('_', " ")))
    }

    /// The line for an entry to `zone_id`. Inside the Mog House the line
    /// names the floor, whether the player logged in or came from the town.
    pub(crate) fn entry_line(
        &self,
        zone_id: u16,
        mog_house: Option<MogHouseFloor>,
    ) -> Option<ChatLine> {
        let name = match mog_house {
            None => self.name(zone_id)?,
            Some(MogHouseFloor::First) => "Mog House 1F".to_string(),
            Some(MogHouseFloor::Second) => "Mog House 2F".to_string(),
        };
        Some(ChatLine::plain(
            ChatChannel::Area,
            "",
            format!("=== Area: {name} ==="),
        ))
    }
}

/// The Mog House floor the player entered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MogHouseFloor {
    First,
    Second,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names() -> AreaNames {
        AreaNames(
            ["unknown", "Phanauet Channel", "none"]
                .map(String::from)
                .to_vec(),
        )
    }

    #[test]
    fn the_table_names_a_zone_and_the_zone_table_covers_its_gaps() {
        let names = names();
        let line = names.entry_line(1, None).expect("named zone");
        assert_eq!(line.channel, ChatChannel::Area);
        assert_eq!(line.text, "=== Area: Phanauet Channel ===");
        assert_eq!(
            names.entry_line(2, None).expect("fallback").text,
            "=== Area: Carpenters Landing ==="
        );
        assert_eq!(
            names.entry_line(235, None).expect("past the table").text,
            "=== Area: Bastok Markets ==="
        );
        assert!(names.entry_line(u16::MAX, None).is_none());
    }

    #[test]
    fn the_mog_house_line_names_the_floor() {
        for (floor, text) in [
            (MogHouseFloor::First, "=== Area: Mog House 1F ==="),
            (MogHouseFloor::Second, "=== Area: Mog House 2F ==="),
        ] {
            let line = names().entry_line(1, Some(floor)).expect("house line");
            assert_eq!(line.channel, ChatChannel::Area);
            assert_eq!(line.text, text);
        }
    }
}
