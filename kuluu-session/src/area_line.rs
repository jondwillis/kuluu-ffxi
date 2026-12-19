//! The area line: the reference prints `=== Area: Bastok Markets ===` as the
//! first log line after login and after each zone change. Entry to the Mog
//! House, from the town or by login, prints `=== Area: Mog House 1F ===`; a
//! floor change prints the line for the floor entered (bead
//! kuluu-next-f6s0.24.7, paired trial on game 30261102_0).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use ffxi_dat::archive::DatRoot;

use crate::state::{ChatChannel, ChatLine};

/// The name the area-name table gives a zone it does not name.
const UNNAMED: &str = "none";

/// Full area names by zone id, read once from the install.
#[derive(Default)]
pub(crate) struct AreaNames {
    names: Vec<String>,
    fallback_logged: AtomicBool,
}

impl AreaNames {
    pub(crate) fn open(root: Option<&Arc<DatRoot>>) -> Self {
        let Some(root) = root else {
            return Self::default();
        };
        if let Some(file_id) = ffxi_dat::zone_short_names::area_names_file_id(root) {
            let path = root
                .resolve(file_id)
                .map(|loc| loc.path_under(root).display().to_string())
                .unwrap_or_default();
            tracing::info!(
                file_id,
                path = %path,
                "area-name table resolved from the install index"
            );
        }
        let names = ffxi_dat::zone_short_names::read_area_names(root);
        if names.is_empty() {
            tracing::warn!("area-name table unavailable; area lines use fallback zone names");
        }
        Self {
            names,
            fallback_logged: AtomicBool::new(false),
        }
    }

    #[cfg(test)]
    pub(crate) fn from_names(names: Vec<String>) -> Self {
        Self {
            names,
            fallback_logged: AtomicBool::new(false),
        }
    }

    /// The area name for `zone_id`: the install's table, else the zone table.
    /// The first fallback logs once so a missing table entry is visible.
    pub(crate) fn name(&self, zone_id: u16) -> Option<String> {
        if let Some(name) = self
            .names
            .get(zone_id as usize)
            .filter(|name| zone_id != 0 && !name.is_empty() && name.as_str() != UNNAMED)
        {
            return Some(name.clone());
        }
        let name = ffxi_zone::zone_name(zone_id).map(|name| name.replace('_', " "))?;
        if !self.fallback_logged.swap(true, Ordering::Relaxed) {
            tracing::warn!(
                zone_id,
                name = %name,
                "area-name table has no entry for the zone; using the fallback zone name"
            );
        }
        Some(name)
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
        AreaNames::from_names(
            ["unknown", "Phanauet Channel", "none"]
                .map(String::from)
                .to_vec(),
        )
    }

    fn zone_names(entries: &[(usize, &str)]) -> AreaNames {
        let len = entries.iter().map(|(zone, _)| zone + 1).max().unwrap_or(0);
        let mut names = vec![String::new(); len];
        for &(zone, name) in entries {
            names[zone] = name.to_string();
        }
        AreaNames::from_names(names)
    }

    #[test]
    fn the_table_names_abyssea_feretory_escha_and_reisenjima() {
        let names = zone_names(&[
            (132, "Abyssea - La Theine"),
            (285, "Feretory"),
            (289, "Escha - Ru'Aun"),
            (291, "Reisenjima"),
        ]);
        for (zone, text) in [
            (132, "=== Area: Abyssea - La Theine ==="),
            (285, "=== Area: Feretory ==="),
            (289, "=== Area: Escha - Ru'Aun ==="),
            (291, "=== Area: Reisenjima ==="),
        ] {
            let line = names.entry_line(zone, None).expect("named zone");
            assert_eq!(line.channel, ChatChannel::Area);
            assert_eq!(line.text, text, "zone {zone}");
        }
        assert!(
            !names.fallback_logged.load(Ordering::Relaxed),
            "named zones do not use the fallback"
        );
    }

    #[test]
    fn the_fallback_logs_once_for_ids_the_install_does_not_name() {
        let names = zone_names(&[(1, "Phanauet Channel"), (49, "none")]);
        assert!(!names.fallback_logged.load(Ordering::Relaxed));
        assert_eq!(
            names.entry_line(2, None).expect("fallback").text,
            "=== Area: Carpenters Landing ==="
        );
        assert!(names.fallback_logged.load(Ordering::Relaxed));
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
