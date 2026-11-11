//! The area line: the reference prints `=== Area: Bastok Markets ===` as the
//! first log line after login and after each zone change, and prints none on
//! entry to the Mog House (kuluu-next-qpay,
//! artifacts/nameplate-size-20261110/reference-v34-chatzone).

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
    fn name(&self, zone_id: u16) -> Option<String> {
        self.0
            .get(zone_id as usize)
            .filter(|name| zone_id != 0 && !name.is_empty() && name.as_str() != UNNAMED)
            .cloned()
            .or_else(|| ffxi_zone::zone_name(zone_id).map(|name| name.replace('_', " ")))
    }

    /// The line for an entry to `zone_id`. The Mog House entry has none.
    pub(crate) fn entry_line(&self, zone_id: u16, in_mog_house: bool) -> Option<ChatLine> {
        if in_mog_house {
            return None;
        }
        let name = self.name(zone_id)?;
        Some(ChatLine::plain(
            ChatChannel::Area,
            "",
            format!("=== Area: {name} ==="),
        ))
    }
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
        let line = names.entry_line(1, false).expect("named zone");
        assert_eq!(line.channel, ChatChannel::Area);
        assert_eq!(line.text, "=== Area: Phanauet Channel ===");
        assert_eq!(
            names.entry_line(2, false).expect("fallback").text,
            "=== Area: Carpenters Landing ==="
        );
        assert_eq!(
            names.entry_line(235, false).expect("past the table").text,
            "=== Area: Bastok Markets ==="
        );
        assert!(names.entry_line(u16::MAX, false).is_none());
    }

    #[test]
    fn the_mog_house_entry_has_no_area_line() {
        assert!(names().entry_line(1, true).is_none());
    }
}
