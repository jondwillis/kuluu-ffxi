use super::{MapMarker, MapMarkers, MARKER_SLOTS, MARKER_SLOT_ROWS};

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

    /// The rows the Markers list shows: the user slots, or in an event view
    /// the landmarks on the second page with the user's first page.
    pub fn listed(&self, zone: u16, event_view: bool) -> [Option<&MapMarker>; MARKER_SLOTS] {
        let mut slots = self.slots(zone);
        if event_view {
            let landmarks = self.landmark_slots(zone);
            slots[MARKER_SLOT_ROWS..].copy_from_slice(&landmarks);
        }
        slots
    }
}
