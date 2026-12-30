use super::{MapScreenState, MapSubMode, MapZoom};

#[derive(Clone, Copy)]
pub struct EventMapSelection {
    pub requested_submap: i16,
    pub record: ffxi_dat::main_dll::ZoneMapRecord,
}

impl MapScreenState {
    /// Enter the event-opened view: opaque Markers list at the event zoom,
    /// without the Map command menu. Keeps the player's zoom for the exit.
    pub fn enter_event_view(&mut self) {
        if !self.event_view {
            self.zoom_before_event = Some(self.zoom);
        }
        self.zoom = if self
            .event_selection
            .is_some_and(|map| map.record.key_item.is_none())
        {
            MapZoom::fit()
        } else {
            MapZoom(MapZoom::EVENT)
        };
        self.mode = MapSubMode::Markers;
        self.marker_page = 1;
        self.party_page = None;
        self.cursor = 0;
        self.event_view = true;
    }

    /// An event map fades out. The reference drops the marker list, the grid label and
    /// every mark on the sheet when the fade starts
    /// (docs/event-map-close-paired-implement-2d89-20261229.json).
    pub fn closing(&self) -> bool {
        self.close_opacity.is_some()
    }

    /// Leave the event-opened view and give the player's zoom back.
    pub fn leave_event_view(&mut self) {
        if let Some(zoom) = self.zoom_before_event.take() {
            self.zoom = zoom;
        }
        self.event_view = false;
        self.close_opacity = None;
        self.event_selection = None;
        self.marker_menu_open = false;
        self.marker_entry = None;
        self.map_cursor = None;
    }
}
