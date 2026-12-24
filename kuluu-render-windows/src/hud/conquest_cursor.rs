//! The Conquest map's free cursor and the map pan that follows it.
//!
//! Observed on the reference at 1280 by 720
//! (`docs/conquest-region-november-observations.json`, `kuluu_view`): the
//! map opens with the cursor on the current zone's marker, a held direction
//! moves the cursor at a constant speed, and the map scrolls when the cursor
//! reaches the lower edge of a middle band.

use bevy::prelude::Vec2;
use ffxi_dat::conquest_regions::ConquestMarker;

use super::conquest_map::ConquestMapLocations;

/// The map's side in viewport heights: 5.75 screen pixels for each of its
/// 512 units at 720 lines.
pub const MAP_SIDE: f32 = 512.0 * 5.75 / 720.0;

/// Cursor speed in map sides per second: 2.61 map units per 34.2 ms frame.
const CURSOR_SPEED: f32 = 2.61 / 0.0342 / 512.0;

/// Where the cursor stands when the map opens, as fractions of the viewport.
const OPEN_AT: Vec2 = Vec2::new(0.39, 0.5);

/// Jeuno's place among the city markers.
pub(super) const JEUNO_CITY: usize = 3;

/// The cursor's vertical band, in viewport heights. The lower edge is
/// observed. The upper edge mirrors it and is not observed.
const BAND_Y: (f32, f32) = (0.4, 0.6);

/// The cursor's horizontal band, in viewport widths. The reference did not
/// scroll with the cursor at 0.66; the edges themselves are not observed.
const BAND_X: (f32, f32) = (0.2, 0.8);

#[derive(Debug, Clone, PartialEq)]
pub struct ConquestCursor {
    /// Position on the map, each axis from 0 to 1.
    pub position: Vec2,
    pub candidates: Vec<ConquestMarker>,
}

impl ConquestCursor {
    pub fn at(locations: &ConquestMapLocations, position: Vec2) -> Self {
        Self {
            position,
            candidates: locations.city_region_candidates_at(position),
        }
    }

    pub fn for_zone(locations: &ConquestMapLocations, zone: u16) -> Option<Self> {
        let position = locations.marker_position(locations.marker_for_zone(zone)?)?;
        Some(Self::at(locations, position))
    }

    pub fn move_to(&mut self, locations: &ConquestMapLocations, position: Vec2) {
        *self = Self::at(locations, position);
    }

    /// Returns None for zero or overlapping candidates; eligibility is separate.
    pub fn unique_candidate(&self) -> Option<ConquestMarker> {
        match self.candidates.as_slice() {
            [marker] => Some(*marker),
            _ => None,
        }
    }
}

/// The cursor and the scrolled position of the map under it.
#[derive(Debug, Clone, PartialEq)]
pub struct MapView {
    pub cursor: ConquestCursor,
    /// The map's top left corner, in viewport heights from the window's.
    pub origin: Vec2,
}

impl MapView {
    /// Opens on the marker of `zone`. The reference opened Al Taieu, a zone
    /// with no marker, on Jeuno. Without a zone it opens on the map's middle.
    /// `aspect` is the viewport's width over its height.
    pub fn open(locations: &ConquestMapLocations, zone: Option<u16>, aspect: f32) -> Self {
        let cursor = zone
            .and_then(|zone| {
                ConquestCursor::for_zone(locations, zone).or_else(|| {
                    let jeuno = locations.marker_position(ConquestMarker::City(JEUNO_CITY))?;
                    Some(ConquestCursor::at(locations, jeuno))
                })
            })
            .unwrap_or_else(|| ConquestCursor::at(locations, Vec2::splat(0.5)));
        Self::on(cursor, aspect)
    }

    /// Opens with `cursor` where the map always opens it.
    pub fn on(cursor: ConquestCursor, aspect: f32) -> Self {
        let origin = OPEN_AT * Vec2::new(aspect, 1.0) - cursor.position * MAP_SIDE;
        Self { cursor, origin }
    }

    /// Keeps the map over the whole window. The reference's Colonization
    /// map, whose city lies near the east edge, opens this way
    /// (artifacts/parity-survey-61fc/w9/pairs/ri12.png).
    pub fn cover(&mut self, aspect: f32) {
        let low = Vec2::new(aspect - MAP_SIDE, 1.0 - MAP_SIDE).min(Vec2::ZERO);
        self.origin = self.origin.clamp(low, Vec2::ZERO);
    }

    /// The cursor's place in the window, in viewport heights.
    pub fn cursor_screen(&self) -> Vec2 {
        self.origin + self.cursor.position * MAP_SIDE
    }

    /// Moves the cursor along `direction` (each axis -1, 0 or 1) for
    /// `seconds`, then scrolls the map to keep the cursor inside its band.
    pub fn advance(
        &mut self,
        locations: &ConquestMapLocations,
        direction: Vec2,
        seconds: f32,
        aspect: f32,
    ) {
        if direction != Vec2::ZERO {
            let position = (self.cursor.position + direction * CURSOR_SPEED * seconds)
                .clamp(Vec2::ZERO, Vec2::ONE);
            self.cursor.move_to(locations, position);
        }
        let screen = self.cursor_screen();
        let low = Vec2::new(BAND_X.0 * aspect, BAND_Y.0);
        let high = Vec2::new(BAND_X.1 * aspect, BAND_Y.1);
        self.origin += screen.clamp(low, high) - screen;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ASPECT: f32 = 16.0 / 9.0;

    fn locations() -> ConquestMapLocations {
        ConquestMapLocations::for_tests(&[Vec2::new(0.3, 0.3)], &[Vec2::new(0.6, 0.6)])
    }

    #[test]
    fn overlapping_candidates_remain_undecided() {
        let mut cursor = ConquestCursor {
            position: Vec2::ZERO,
            candidates: Vec::new(),
        };
        assert!(cursor.unique_candidate().is_none());
        cursor.candidates.push(ConquestMarker::City(0));
        assert_eq!(cursor.unique_candidate(), Some(ConquestMarker::City(0)));
        cursor.candidates.push(ConquestMarker::Region(0));
        assert!(cursor.unique_candidate().is_none());
    }

    #[test]
    fn a_zone_without_a_marker_opens_on_jeuno() {
        let cities = [0.1, 0.2, 0.3, 0.7].map(Vec2::splat);
        let locations = ConquestMapLocations::for_tests(&cities, &[]);
        let view = MapView::open(&locations, Some(33), ASPECT);
        assert_eq!(view.cursor.position, cities[JEUNO_CITY]);
        assert_eq!(
            view.cursor.unique_candidate(),
            Some(ConquestMarker::City(JEUNO_CITY))
        );
    }

    #[test]
    fn the_map_opens_with_the_cursor_left_of_the_middle() {
        let view = MapView::open(&locations(), None, ASPECT);
        assert_eq!(view.cursor.position, Vec2::splat(0.5));
        let screen = view.cursor_screen();
        assert!((screen.x - 0.39 * ASPECT).abs() < 1e-5);
        assert!((screen.y - 0.5).abs() < 1e-5);
    }

    #[test]
    fn a_held_direction_moves_the_cursor_and_selects_the_marker_it_reaches() {
        let locations = locations();
        let mut view = MapView::open(&locations, None, ASPECT);
        view.cursor.move_to(&locations, Vec2::new(0.3, 0.2));
        // 76 map units a second: half a second covers about 0.0745 of the map.
        view.advance(&locations, Vec2::Y, 0.5, ASPECT);
        assert!((view.cursor.position.y - 0.2745).abs() < 1e-3);
        assert!(view.cursor.unique_candidate().is_none());
        view.advance(&locations, Vec2::Y, 0.17, ASPECT);
        assert_eq!(
            view.cursor.unique_candidate(),
            Some(ConquestMarker::City(0))
        );
    }

    #[test]
    fn the_map_scrolls_when_the_cursor_leaves_its_band() {
        let locations = locations();
        let mut view = MapView::open(&locations, None, ASPECT);
        let origin = view.origin;
        // The band's lower edge is 0.1 viewport heights below the cursor.
        let to_edge = 0.1 / MAP_SIDE / CURSOR_SPEED;
        view.advance(&locations, Vec2::Y, to_edge * 0.9, ASPECT);
        assert_eq!(view.origin, origin);
        view.advance(&locations, Vec2::Y, to_edge, ASPECT);
        assert!(view.origin.y < origin.y);
        assert_eq!(view.origin.x, origin.x);
        assert!((view.cursor_screen().y - 0.6).abs() < 1e-5);
    }

    #[test]
    fn the_cursor_stops_at_the_map_edge() {
        let locations = locations();
        let mut view = MapView::open(&locations, None, ASPECT);
        view.advance(&locations, Vec2::new(-1.0, -1.0), 60.0, ASPECT);
        assert_eq!(view.cursor.position, Vec2::ZERO);
    }
}
