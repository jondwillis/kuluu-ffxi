//! The Map window's Change Map list, the reference "Search by Area" picker.
//!
//! The list has three pages. The region page opens with "Current Area" and then
//! lists each region that holds at least one owned map, with the count of its
//! owned zones. A region opens its owned zones, and a zone with more than one
//! map opens its floors. Ownership comes from the player's map key items, so
//! the rows are rebuilt from the snapshot on every call and a new key item
//! shows at once.
//!
//! Observed in the reference (docs/change-map-region-observations.json): the
//! region rows and their order, the bracket counts, and the area rows with a
//! short name beside each. A region counts and lists a zone when the player
//! holds its list key item (docs/map-auction-emote-rules-20261228.md). Not
//! observed: a page for floors. This module lists the zones in table order and
//! shows floors only when a zone has several owned maps.

use std::collections::BTreeMap;

use bevy::prelude::*;
use kuluu_snapshot::AreaPickList;

use crate::hud::map_screen::{MapScreenState, MapZoom};

/// The first row of the region page.
pub const CURRENT_AREA_LABEL: &str = "Current Area";
/// Text shown beside [`CURRENT_AREA_LABEL`].
pub const CURRENT_AREA_DETAIL: &str = "(Area)";
/// Title the reference gives the whole picker.
pub use super::player_search::SEARCH_BY_AREA_TITLE;

/// One region of the catalog: its name id and zones, in the client's order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogRegion {
    pub name_id: u8,
    pub zones: Vec<u16>,
}

/// What the Change Map list may offer, read once from the install.
///
/// `zones` and `zone_keys` come from the FFXiMain.dll build's zone-map table rather
/// than POLUtils' map table, because [`crate::hud::map_screen::load_viewed_map`]
/// resolves a row by indexing the DLL's records and the two tables disagree in
/// both directions: POLUtils lists pre-CoP maps the DLL dropped (zone 238: 3
/// against 2), misses maps the DLL has (zone 50: 1 against 2) and omits 36
/// zones whose maps ship. A POLUtils-built list would hide resolvable maps and
/// offer rows that preview blank.
#[derive(Resource, Default)]
pub struct ChangeMapCatalog {
    zones: BTreeMap<u16, u8>,
    zone_keys: BTreeMap<u16, Vec<Option<u16>>>,
    area_keys: BTreeMap<u16, u16>,
    regions: Vec<CatalogRegion>,
    region_names: Vec<String>,
    zone_names: Vec<String>,
    zone_short_names: Vec<String>,
}

impl ChangeMapCatalog {
    pub fn from_dll(dll: &ffxi_dat::main_dll::MainDll) -> Self {
        let zone_keys = dll.zone_map_key_items();
        Self {
            zones: zone_keys
                .iter()
                .filter_map(|(zone, keys)| Some((*zone, u8::try_from(keys.len()).ok()?)))
                .collect(),
            zone_keys,
            area_keys: dll.zone_area_key_items(),
            regions: dll
                .change_map_regions()
                .into_iter()
                .map(|row| CatalogRegion {
                    name_id: row.name_id,
                    zones: row.zones,
                })
                .collect(),
            ..Self::default()
        }
    }

    /// Adds the install's region, area and short area names. The area tables are the ones the
    /// pinned client names areas from; `zone_short_names`' XiString pair names later areas
    /// wrongly or not at all.
    pub fn with_names(mut self, root: &ffxi_dat::archive::DatRoot) -> Self {
        self.region_names = ffxi_dat::change_map_regions::read_region_names(root);
        self.zone_names = ffxi_dat::zone_short_names::read_area_names(root);
        self.zone_short_names = ffxi_dat::zone_short_names::read_area_short_names(root);
        self
    }

    pub fn map_count(&self, zone: u16) -> u8 {
        self.zones.get(&zone).copied().unwrap_or(0)
    }

    pub fn is_empty(&self) -> bool {
        self.zones.is_empty()
    }

    fn region_name(&self, name_id: u8) -> Option<String> {
        self.region_names
            .get(usize::from(name_id))
            .filter(|name| !name.is_empty())
            .cloned()
    }

    fn has_zone_name(&self, zone: u16) -> bool {
        self.named_zone(zone).is_some()
    }

    fn named_zone(&self, zone: u16) -> Option<&String> {
        self.zone_names
            .get(usize::from(zone))
            .filter(|name| !name.is_empty() && *name != "none")
    }

    fn zone_name(&self, zone: u16) -> String {
        self.named_zone(zone)
            .cloned()
            .unwrap_or_else(|| format!("Zone #{zone}"))
    }

    /// The map indices of `zone` the player may view: a map that names no key
    /// item, or one the player holds. A zone with no owned map has no floors.
    fn owned_maps(&self, zone: u16, owned: &[u16]) -> Vec<u8> {
        let Some(keys) = self.zone_keys.get(&zone) else {
            return Vec::new();
        };
        let held = |key: &Option<u16>| key.is_some_and(|k| owned.contains(&k));
        if !keys.iter().any(held) {
            return Vec::new();
        }
        keys.iter()
            .enumerate()
            .filter(|(_, key)| key.is_none() || held(key))
            .filter_map(|(i, _)| u8::try_from(i).ok())
            .collect()
    }

    /// Zones of a region whose list key item the player holds, in table order.
    fn owned_zones(&self, region: usize, owned: &[u16]) -> Vec<u16> {
        let Some(region) = self.regions.get(region) else {
            return Vec::new();
        };
        region
            .zones
            .iter()
            .copied()
            .filter(|zone| self.area_keys.get(zone).is_some_and(|k| owned.contains(k)))
            .collect()
    }
}

/// Which page of the picker is showing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ChangeMapPage {
    /// Current Area, then the regions.
    #[default]
    Regions,
    /// The owned zones of the region at this catalog row.
    Areas(usize),
    /// The owned floors of this zone.
    Floors(u16),
}

/// What confirming a row does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeMapChoice {
    CurrentArea,
    Region(usize),
    Area(u16),
    Floor(u16, u8),
}

/// One row of the list: its text, the text at the row's right edge, and what
/// confirming it does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangeMapRow {
    pub label: String,
    pub detail: String,
    pub choice: ChangeMapChoice,
}

/// The rows of `page` for a player holding the key items `owned`. The key
/// handler indexes this same list, so the drawn rows and the confirmed target
/// cannot drift apart.
pub fn change_map_rows(
    page: ChangeMapPage,
    catalog: &ChangeMapCatalog,
    owned: &[u16],
) -> Vec<ChangeMapRow> {
    match page {
        ChangeMapPage::Regions => {
            let current = ChangeMapRow {
                label: CURRENT_AREA_LABEL.to_string(),
                detail: CURRENT_AREA_DETAIL.to_string(),
                choice: ChangeMapChoice::CurrentArea,
            };
            let regions = catalog
                .regions
                .iter()
                .enumerate()
                .filter_map(|(i, region)| {
                    let count = catalog.owned_zones(i, owned).len();
                    let label = catalog.region_name(region.name_id)?;
                    (count > 0).then(|| ChangeMapRow {
                        label,
                        detail: format!("[{count}]"),
                        choice: ChangeMapChoice::Region(i),
                    })
                });
            std::iter::once(current).chain(regions).collect()
        }
        ChangeMapPage::Areas(region) => catalog
            .owned_zones(region, owned)
            .into_iter()
            .map(|zone| ChangeMapRow {
                label: catalog.zone_name(zone),
                detail: catalog
                    .zone_short_names
                    .get(usize::from(zone))
                    .map(|short| format!("({short})"))
                    .unwrap_or_default(),
                choice: ChangeMapChoice::Area(zone),
            })
            .collect(),
        ChangeMapPage::Floors(zone) => catalog
            .owned_maps(zone, owned)
            .into_iter()
            .enumerate()
            .map(|(floor, index)| ChangeMapRow {
                label: catalog.zone_name(zone),
                detail: format!("[{}]", floor + 1),
                choice: ChangeMapChoice::Floor(zone, index),
            })
            .collect(),
    }
}

/// The rows of an event's zone window, a picker over the same regions. The
/// region page (`region` is `None`) has no Current Area row, and each area row
/// shows the zone's level. A zone is listed when the event offers it, the
/// character has `visited` it and the install names it
/// (docs/leftover-cause-specs-implement-8d80-w19-20261223.json).
pub fn area_pick_rows(
    region: Option<usize>,
    catalog: &ChangeMapCatalog,
    offered: &AreaPickList,
    visited: impl Fn(u16) -> bool,
) -> Vec<ChangeMapRow> {
    let listed = |region: &CatalogRegion| -> Vec<(u16, u8)> {
        region
            .zones
            .iter()
            .filter_map(|zone| {
                let row = offered.zones.iter().find(|row| row.zone == *zone)?;
                (visited(*zone) && catalog.has_zone_name(*zone)).then_some((*zone, row.level))
            })
            .collect()
    };
    match region {
        None => catalog
            .regions
            .iter()
            .enumerate()
            .filter_map(|(i, region)| {
                let count = listed(region).len();
                let label = catalog.region_name(region.name_id)?;
                (count > 0).then(|| ChangeMapRow {
                    label,
                    detail: format!("[{count}]"),
                    choice: ChangeMapChoice::Region(i),
                })
            })
            .collect(),
        Some(region) => catalog
            .regions
            .get(region)
            .map(listed)
            .unwrap_or_default()
            .into_iter()
            .map(|(zone, level)| ChangeMapRow {
                label: catalog.zone_name(zone),
                detail: format!("Lv {level}~"),
                choice: ChangeMapChoice::Area(zone),
            })
            .collect(),
    }
}

/// What a confirm did to the picker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeMapStep {
    /// The page changed or the row was out of range; the picker stays open.
    Stay,
    /// A map was chosen. The picker is closed and the Map window shows it.
    Chosen,
}

impl MapScreenState {
    /// Rewinds the picker to its region page.
    pub fn reset_change_map(&mut self) {
        self.change_page = ChangeMapPage::Regions;
        self.change_stack.clear();
    }

    fn open_change_page(&mut self, page: ChangeMapPage) {
        self.change_stack.push((self.change_page, self.cursor));
        self.change_page = page;
        self.cursor = 0;
    }

    /// Confirms the cursor row. `live_zone` is the zone the player stands in.
    /// Current Area, and the live zone's first map, show the live map: the Map
    /// window then follows the player again, zoomed out to fit.
    pub fn confirm_change_map(
        &mut self,
        catalog: &ChangeMapCatalog,
        owned: &[u16],
        live_zone: u16,
    ) -> ChangeMapStep {
        let rows = change_map_rows(self.change_page, catalog, owned);
        let Some(row) = rows.get(self.cursor) else {
            return ChangeMapStep::Stay;
        };
        match row.choice {
            ChangeMapChoice::CurrentArea => {
                self.viewed = None;
                self.zoom = MapZoom::fit();
                self.focus = None;
                self.close_change_map();
                ChangeMapStep::Chosen
            }
            ChangeMapChoice::Region(region) => {
                self.open_change_page(ChangeMapPage::Areas(region));
                ChangeMapStep::Stay
            }
            ChangeMapChoice::Area(zone) => {
                let floors = catalog.owned_maps(zone, owned);
                match floors.as_slice() {
                    [only] => self.choose_map(zone, *only, live_zone),
                    _ => {
                        self.open_change_page(ChangeMapPage::Floors(zone));
                        ChangeMapStep::Stay
                    }
                }
            }
            ChangeMapChoice::Floor(zone, index) => self.choose_map(zone, index, live_zone),
        }
    }

    fn choose_map(&mut self, zone: u16, index: u8, live_zone: u16) -> ChangeMapStep {
        self.viewed = ((zone, index) != (live_zone, 0)).then_some((zone, index));
        self.close_change_map();
        ChangeMapStep::Chosen
    }

    /// Leaves the picker for the command menu, keeping the chosen map.
    fn close_change_map(&mut self) {
        self.reset_change_map();
        self.mode = crate::hud::map_screen::MapSubMode::Command;
        self.cursor = self.command_cursor;
    }

    /// Backs out of one page. `true` once the picker closes to the command
    /// menu. The shown map stays as the last choice left it.
    pub fn back_change_map(&mut self) -> bool {
        match self.change_stack.pop() {
            Some((page, cursor)) => {
                self.change_page = page;
                self.cursor = cursor;
                false
            }
            None => {
                self.close_change_map();
                true
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OWNED_SAN_DORIA: u16 = 385;
    const OWNED_FRONT: u16 = 402;

    fn catalog() -> ChangeMapCatalog {
        let zone = |keys: &[Option<u16>]| keys.to_vec();
        ChangeMapCatalog {
            zones: BTreeMap::new(),
            zone_keys: BTreeMap::from([
                (230, zone(&[Some(OWNED_SAN_DORIA)])),
                (231, zone(&[Some(OWNED_SAN_DORIA)])),
                (234, zone(&[Some(386)])),
                (100, zone(&[Some(OWNED_SAN_DORIA)])),
                (1, zone(&[None])),
                (
                    200,
                    zone(&[Some(OWNED_FRONT), Some(OWNED_FRONT), Some(500)]),
                ),
            ]),
            area_keys: BTreeMap::from([
                (230, OWNED_SAN_DORIA),
                (231, OWNED_SAN_DORIA),
                (234, 386),
                (100, OWNED_SAN_DORIA),
                (200, OWNED_FRONT),
            ]),
            regions: vec![
                CatalogRegion {
                    name_id: 0,
                    zones: vec![230, 231],
                },
                CatalogRegion {
                    name_id: 1,
                    zones: vec![234],
                },
                CatalogRegion {
                    name_id: 4,
                    zones: vec![1, 100],
                },
                CatalogRegion {
                    name_id: 34,
                    zones: vec![200],
                },
                CatalogRegion {
                    name_id: 99,
                    zones: vec![230],
                },
            ],
            region_names: [
                "San d'Oria".into(),
                "Bastok".into(),
                "Windurst".into(),
                "Jeuno".into(),
                "Ronfaure".into(),
            ]
            .into_iter()
            .chain((5..34).map(|_| String::new()))
            .chain(["The Ronfaure Front".into()])
            .collect(),
            zone_names: {
                let mut names = vec![String::new(); 235];
                names[1] = "Phanauet Channel".into();
                names[200] = "Garlaige Citadel".into();
                names[230] = "Southern San d'Oria".into();
                names[231] = "Northern San d'Oria".into();
                names
            },
            zone_short_names: {
                let mut names = vec![String::new(); 235];
                names[230] = "SSandOria".into();
                names[231] = "NSandOria".into();
                names
            },
        }
    }

    fn labels(rows: &[ChangeMapRow]) -> Vec<(&str, &str)> {
        rows.iter()
            .map(|r| (r.label.as_str(), r.detail.as_str()))
            .collect()
    }

    fn offered(zones: &[(u16, u8)]) -> AreaPickList {
        AreaPickList {
            zones: zones
                .iter()
                .map(|&(zone, level)| kuluu_snapshot::AreaPickZone { zone, level })
                .collect(),
        }
    }

    #[test]
    fn the_zone_window_lists_offered_visited_named_zones_with_their_level() {
        let catalog = catalog();
        let offered = offered(&[(1, 3), (100, 5), (230, 1), (231, 8), (234, 9)]);
        // 100 and 234 have no name; 1 is not visited.
        let visited = |zone: u16| zone != 1;
        let regions = area_pick_rows(None, &catalog, &offered, visited);
        assert_eq!(
            labels(&regions),
            [("San d'Oria", "[2]")],
            "a region page holds no Current Area row and no empty region"
        );
        assert_eq!(regions[0].choice, ChangeMapChoice::Region(0));
        let areas = area_pick_rows(Some(0), &catalog, &offered, visited);
        assert_eq!(
            labels(&areas),
            [
                ("Southern San d'Oria", "Lv 1~"),
                ("Northern San d'Oria", "Lv 8~"),
            ]
        );
        assert_eq!(areas[1].choice, ChangeMapChoice::Area(231));
    }

    #[test]
    fn the_zone_window_hides_a_zone_the_event_does_not_offer() {
        let areas = area_pick_rows(Some(0), &catalog(), &offered(&[(231, 8)]), |_| true);
        assert_eq!(labels(&areas), [("Northern San d'Oria", "Lv 8~")]);
    }

    #[test]
    fn the_region_page_opens_on_current_area_then_owned_regions_with_counts() {
        let rows = change_map_rows(
            ChangeMapPage::Regions,
            &catalog(),
            &[OWNED_SAN_DORIA, OWNED_FRONT],
        );
        assert_eq!(
            labels(&rows),
            [
                ("Current Area", "(Area)"),
                ("San d'Oria", "[2]"),
                ("Ronfaure", "[1]"),
                ("The Ronfaure Front", "[1]"),
            ]
        );
    }

    #[test]
    fn a_region_without_an_owned_map_or_a_name_is_not_listed() {
        let rows = change_map_rows(ChangeMapPage::Regions, &catalog(), &[]);
        assert_eq!(labels(&rows), [("Current Area", "(Area)")]);
        // Region 99 shares San d'Oria's zones but has no name to show.
        let rows = change_map_rows(ChangeMapPage::Regions, &catalog(), &[OWNED_SAN_DORIA]);
        assert!(rows.iter().all(|r| r.label != "Zone #0"));
        assert_eq!(rows.len(), 3);
    }

    #[test]
    fn a_zone_that_names_no_key_item_does_not_count() {
        let rows = change_map_rows(ChangeMapPage::Regions, &catalog(), &[OWNED_SAN_DORIA]);
        let ronfaure = rows.iter().find(|r| r.label == "Ronfaure").unwrap();
        assert_eq!(ronfaure.detail, "[1]");
    }

    #[test]
    fn a_zone_counts_only_with_its_list_key_item_not_any_owned_map() {
        let mut catalog = catalog();
        catalog.area_keys.remove(&200);
        let rows = change_map_rows(ChangeMapPage::Regions, &catalog, &[OWNED_FRONT]);
        assert_eq!(labels(&rows), [("Current Area", "(Area)")]);
    }

    #[test]
    fn the_area_page_lists_owned_zones_in_table_order_with_short_names() {
        let rows = change_map_rows(ChangeMapPage::Areas(0), &catalog(), &[OWNED_SAN_DORIA]);
        assert_eq!(
            labels(&rows),
            [
                ("Southern San d'Oria", "(SSandOria)"),
                ("Northern San d'Oria", "(NSandOria)"),
            ]
        );
        assert_eq!(rows[0].choice, ChangeMapChoice::Area(230));
    }

    #[test]
    fn the_floor_page_numbers_the_owned_floors_of_the_area() {
        let rows = change_map_rows(ChangeMapPage::Floors(200), &catalog(), &[OWNED_FRONT]);
        assert_eq!(
            labels(&rows),
            [("Garlaige Citadel", "[1]"), ("Garlaige Citadel", "[2]")]
        );
        assert_eq!(rows[1].choice, ChangeMapChoice::Floor(200, 1));
    }

    fn state_on(page: ChangeMapPage) -> MapScreenState {
        MapScreenState {
            mode: crate::hud::map_screen::MapSubMode::ChangeMap,
            change_page: page,
            command_cursor: 2,
            ..Default::default()
        }
    }

    #[test]
    fn region_to_area_to_a_single_map_closes_on_that_map() {
        let catalog = catalog();
        let owned = [OWNED_SAN_DORIA];
        let mut state = state_on(ChangeMapPage::Regions);
        state.cursor = 1;
        assert_eq!(
            state.confirm_change_map(&catalog, &owned, 100),
            ChangeMapStep::Stay
        );
        assert_eq!(state.change_page, ChangeMapPage::Areas(0));
        assert_eq!(state.cursor, 0);
        state.cursor = 1;
        assert_eq!(
            state.confirm_change_map(&catalog, &owned, 100),
            ChangeMapStep::Chosen
        );
        assert_eq!(state.viewed, Some((231, 0)));
        assert_eq!(state.mode, crate::hud::map_screen::MapSubMode::Command);
        assert_eq!(state.cursor, 2, "the command cursor is back on Change Map");
        assert_eq!(state.change_page, ChangeMapPage::Regions);
    }

    #[test]
    fn a_zone_with_several_maps_opens_its_floors_and_back_returns_to_its_area() {
        let catalog = catalog();
        let owned = [OWNED_FRONT];
        let mut state = state_on(ChangeMapPage::Regions);
        state.cursor = 1;
        state.confirm_change_map(&catalog, &owned, 100);
        state.cursor = 0;
        state.confirm_change_map(&catalog, &owned, 100);
        assert_eq!(state.change_page, ChangeMapPage::Floors(200));
        state.cursor = 1;
        assert!(!state.back_change_map());
        assert_eq!(state.change_page, ChangeMapPage::Areas(3));
        assert_eq!(state.cursor, 0);
        assert!(!state.back_change_map());
        assert_eq!(state.change_page, ChangeMapPage::Regions);
        assert_eq!(state.cursor, 1);
        assert!(state.back_change_map());
        assert_eq!(state.mode, crate::hud::map_screen::MapSubMode::Command);
    }

    #[test]
    fn current_area_clears_the_preview_and_fits_the_live_map() {
        let catalog = catalog();
        let mut state = state_on(ChangeMapPage::Regions);
        state.viewed = Some((231, 0));
        state.focus = Some(Vec2::new(3.0, 4.0));
        state.cursor = 0;
        assert_eq!(
            state.confirm_change_map(&catalog, &[], 100),
            ChangeMapStep::Chosen
        );
        assert_eq!(state.viewed, None);
        assert_eq!(state.focus, None);
        assert_eq!(state.zoom.get(), MapZoom::MIN);
    }

    #[test]
    fn choosing_the_live_zone_first_map_shows_the_live_map() {
        let catalog = catalog();
        let mut state = state_on(ChangeMapPage::Areas(0));
        state.cursor = 0;
        state.confirm_change_map(&catalog, &[OWNED_SAN_DORIA], 230);
        assert_eq!(state.viewed, None);
    }

    #[test]
    fn backing_out_keeps_the_map_the_last_choice_left() {
        let mut state = state_on(ChangeMapPage::Regions);
        state.viewed = Some((231, 0));
        assert!(state.back_change_map());
        assert_eq!(state.viewed, Some((231, 0)));
    }

    /// Self-skips without an install. The Abyssea region holds the later areas that the
    /// old name tables left unnamed or gave another area's name.
    #[test]
    fn every_listed_area_of_an_install_has_a_name_and_the_list_ends_at_far_east() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let Ok(dll) = ffxi_dat::main_dll::MainDll::load(root.root()) else {
            return;
        };
        let catalog = ChangeMapCatalog::from_dll(&dll).with_names(&root);
        let owned: Vec<u16> = (0..0x1000).collect();
        let regions = change_map_rows(ChangeMapPage::Regions, &catalog, &owned);
        assert_eq!(
            regions.last().map(|row| row.label.as_str()),
            Some("Far East")
        );
        for region in &regions {
            let ChangeMapChoice::Region(index) = region.choice else {
                continue;
            };
            for row in change_map_rows(ChangeMapPage::Areas(index), &catalog, &owned) {
                let ChangeMapChoice::Area(zone) = row.choice else {
                    panic!("{} lists a non-area row", region.label);
                };
                assert!(catalog.has_zone_name(zone), "{} {zone}", region.label);
                assert!(
                    !matches!(row.detail.as_str(), "" | "()" | "(none)"),
                    "{} {zone}",
                    region.label
                );
            }
        }
    }

    #[test]
    fn a_new_key_item_adds_its_region_on_the_next_build() {
        let catalog = catalog();
        let before = change_map_rows(ChangeMapPage::Regions, &catalog, &[OWNED_SAN_DORIA]);
        let after = change_map_rows(
            ChangeMapPage::Regions,
            &catalog,
            &[OWNED_SAN_DORIA, OWNED_FRONT],
        );
        assert_eq!(after.len(), before.len() + 1);
    }
}
