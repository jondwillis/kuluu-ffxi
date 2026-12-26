use super::{
    MapMarker, MapMarkers, MapScreenState, MapSubMode, MARKER_PAGES, MARKER_SLOTS, MARKER_SLOT_ROWS,
};

/// The Markers page that holds the landmarks beside the user's markers: the
/// green one.
const LANDMARK_PAGE: usize = 1;
/// The list slot of the first landmark slot.
const LANDMARK_FIRST_SLOT: usize = LANDMARK_PAGE * MARKER_SLOT_ROWS;

impl MapScreenState {
    /// Whether the map draws the landmarks' dots and names: while the Markers
    /// list shows the green page.
    pub fn shows_landmarks(&self) -> bool {
        self.mode == MapSubMode::Markers
            && self.party_page.is_none()
            && self.marker_page % MARKER_PAGES == LANDMARK_PAGE
    }
}

impl MapMarkers {
    /// The zone's event landmarks by landmark slot.
    pub fn landmark_slots(&self, zone: u16) -> [Option<&MapMarker>; MARKER_SLOT_ROWS] {
        let mut slots = [None; MARKER_SLOT_ROWS];
        for marker in self.landmarks.get(&zone).into_iter().flatten() {
            if let Some(held) = marker
                .slot
                .and_then(|s| slots.get_mut(usize::from(s)))
                .filter(|held| held.is_none())
            {
                *held = Some(marker);
            }
        }
        slots
    }

    /// Replaces what a landmark slot of the zone holds.
    pub fn set_landmark(&mut self, zone: u16, index: usize, marker: Option<MapMarker>) {
        let mut listed = self.landmark_slots(zone).map(|m| m.cloned());
        if let Some(held) = listed.get_mut(index) {
            *held = marker;
        }
        let zone_landmarks = self.landmarks.entry(zone).or_default();
        zone_landmarks.clear();
        for (index, held) in listed.into_iter().enumerate() {
            if let Some(mut held) = held {
                held.slot = u8::try_from(index).ok();
                zone_landmarks.push(held);
            }
        }
    }

    /// The rows the Markers list shows. A held landmark takes its row of the
    /// green page from the user's marker, which stays stored. An event view
    /// shows the landmarks alone there.
    pub fn listed(&self, zone: u16, event_view: bool) -> [Option<&MapMarker>; MARKER_SLOTS] {
        let mut slots = self.slots(zone);
        let page = &mut slots[LANDMARK_FIRST_SLOT..][..MARKER_SLOT_ROWS];
        for (row, landmark) in page.iter_mut().zip(self.landmark_slots(zone)) {
            if event_view || landmark.is_some() {
                *row = landmark;
            }
        }
        slots
    }

    /// The marker each map dot draws: the user slots, then the landmark slots.
    /// With the landmarks shown, one replaces the user's dot of its row.
    pub(super) fn drawn(&self, zone: u16, landmarks_shown: bool) -> Vec<Option<&MapMarker>> {
        let mut user = self.slots(zone);
        let mut landmarks = [None; MARKER_SLOT_ROWS];
        if landmarks_shown {
            landmarks = self.landmark_slots(zone);
            let page = &mut user[LANDMARK_FIRST_SLOT..][..MARKER_SLOT_ROWS];
            for (row, landmark) in page.iter_mut().zip(landmarks) {
                if landmark.is_some() {
                    *row = None;
                }
            }
        }
        user.into_iter().chain(landmarks).collect()
    }

    /// Edits the list row `slot` in the store that row shows.
    pub fn set_listed(&mut self, zone: u16, slot: usize, marker: MapMarker) {
        let landmark = slot.checked_sub(LANDMARK_FIRST_SLOT).filter(|&index| {
            self.landmark_slots(zone)
                .get(index)
                .is_some_and(Option::is_some)
        });
        match landmark {
            Some(index) => self.set_landmark(zone, index, Some(marker)),
            None => self.set_slot(zone, slot, Some(marker)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(name: &str) -> MapMarker {
        MapMarker::at(kuluu_snapshot::Vec3::default(), name)
    }

    fn names(slots: &[Option<&MapMarker>]) -> Vec<(usize, String)> {
        slots
            .iter()
            .enumerate()
            .filter_map(|(slot, held)| held.map(|m| (slot, m.label.clone())))
            .collect()
    }

    fn roster() -> MapMarkers {
        let mut markers = MapMarkers::default();
        markers.set_slot(236, 0, Some(named("red")));
        markers.set_slot(236, 10, Some(named("under")));
        markers.set_slot(236, 11, Some(named("own")));
        markers.set_landmark(236, 0, Some(named("Gwinar")));
        markers
    }

    #[test]
    fn landmarks_are_listed_on_the_green_page_only() {
        let markers = roster();
        let kept: [(usize, String); 2] = [(0, "red".into()), (10, "Gwinar".into())];
        let mut outside = kept.to_vec();
        outside.push((11, "own".into()));
        assert_eq!(names(&markers.listed(236, false)), outside);
        assert_eq!(names(&markers.listed(236, true)), kept);
        assert_eq!(markers.slots(236)[10].unwrap().label, "under");
    }

    #[test]
    fn landmarks_are_drawn_only_while_shown() {
        let markers = roster();
        assert_eq!(
            names(&markers.drawn(236, false)),
            [(0, "red".into()), (10, "under".into()), (11, "own".into())]
        );
        assert_eq!(
            names(&markers.drawn(236, true)),
            [
                (0, "red".into()),
                (11, "own".into()),
                (MARKER_SLOTS, "Gwinar".into())
            ]
        );
    }

    #[test]
    fn an_edit_goes_to_the_store_the_row_shows() {
        let mut markers = roster();
        markers.set_listed(236, 10, named("renamed"));
        assert_eq!(markers.landmark_slots(236)[0].unwrap().label, "renamed");
        assert_eq!(markers.slots(236)[10].unwrap().label, "under");
        markers.set_listed(236, 12, named("new"));
        assert_eq!(markers.slots(236)[12].unwrap().label, "new");
        assert!(markers.landmark_slots(236)[2].is_none());
    }

    #[test]
    fn the_green_page_of_the_markers_list_shows_the_landmarks() {
        let shows = |mode, marker_page, party_page| {
            MapScreenState {
                mode,
                marker_page,
                party_page,
                ..Default::default()
            }
            .shows_landmarks()
        };
        assert!(shows(MapSubMode::Markers, 1, None));
        assert!(!shows(MapSubMode::Markers, 0, None));
        assert!(!shows(MapSubMode::Markers, 1, Some(0)));
        assert!(!shows(MapSubMode::Command, 1, None));
    }
}
