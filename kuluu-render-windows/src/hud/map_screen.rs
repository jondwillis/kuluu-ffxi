mod event_view;
mod landmarks;
mod list_name;
pub use event_view::EventMapSelection;
#[cfg(test)]
mod event_view_tests;
mod marker_menu;
mod no_map_stamp;
#[cfg(test)]
mod panel_list_tests;
mod placed_marker;
mod route_chart;
mod self_marker;
use crate::hud::style::pt;
pub(crate) use list_name::list_name;
pub(super) use marker_menu::update_map_marker_menu;
use marker_menu::{spawn_page_arrows, spawn_slot_menu};
pub use marker_menu::{MapPageArrow, MapSlotMenuRoot};
use no_map_stamp::spawn_no_map_stamp;
pub(crate) use no_map_stamp::update_map_no_map_stamp;
use placed_marker::spawn_placed_markers;
pub(crate) use route_chart::publish_map_route_chart;
use route_chart::update_map_route_chart_layers;
pub use route_chart::MapRouteChartSet;
use self_marker::spawn_self_marker;
pub(crate) use self_marker::{
    animate_map_self_marker, spawn_preview_self_marker, update_map_self_marker,
};
pub use self_marker::{self_marker_blink, MapSelfFacing, MapSelfMarker, MapSelfPaint};

use std::collections::HashMap;

use bevy::prelude::*;
use kuluu_render_ui::list_cursor::ListViewport;
use kuluu_snapshot::SceneSnapshot;

use crate::hud::layout::{HudPlace, HudRegion};
pub use crate::hud::map_change::{
    change_map_rows, ChangeMapCatalog, ChangeMapChoice, ChangeMapPage, ChangeMapRow, ChangeMapStep,
};
use crate::hud::menu_list::{self, MenuList, MenuListRow};
use crate::hud::style::{self, theme};
use crate::hud::zone_flash::ZoneNameResolver;
use crate::minimap::overlay::{self, MarkerContext, MarkerFilters, MarkerNode, MinimapDot};
use crate::minimap::{MapImagePlacement, MinimapMode, MinimapState};
use kuluu_render_core::components::{InGameEntity, IsSelf, WorldEntity};
use kuluu_render_core::entity_table::EntityTable;
use kuluu_render_core::lock_on::LockOn;
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_core::target_state::Target;
use kuluu_render_ui::hud_hide::HudHideExempt;
use kuluu_render_ui::input_mode::{InputMode, MenuKind};
use kuluu_render_ui::nameplate_color::NameColorTable;

use super::style::{MAP_BACKDROP_ALPHA, MAP_IMAGE_ALPHA};

/// The full Map window: its entities and every system that draws or lays it
/// out. `HudPlugin` keeps the shared map-screen state (`MapScreenState`,
/// `MapMarkers`, `ViewedMap`, `MapView`, the Change Map catalog) and its two
/// state systems, the reset on open and the catalog refresh. Input, slash
/// commands and marker persistence therefore still work when this plugin is
/// omitted; the map then opens with nothing drawn.
pub struct MapScreenPresentationPlugin {
    spawn_schedule: bevy::ecs::schedule::InternedScheduleLabel,
}

impl MapScreenPresentationPlugin {
    /// `schedule` spawns the window; the host despawns `InGameEntity` roots.
    pub fn new(schedule: impl bevy::ecs::schedule::ScheduleLabel) -> Self {
        Self {
            spawn_schedule: schedule.intern(),
        }
    }
}

impl Plugin for MapScreenPresentationPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            crate::hud::map_party_markers::MapPartyMarkerPlugin,
            crate::hud::map_teleport_markers::MapTeleportMarkerPlugin,
        ))
        .add_systems(self.spawn_schedule, spawn_map_screen);
        crate::hud::list_view::add_scroll_grip(app);
        app.add_systems(
            Update,
            (drag_widescan_grip, update_widescan_scrollbar)
                .chain()
                .before(update_map_panel),
        )
        .add_systems(
            Update,
            (
                load_viewed_map.after(MapRouteChartSet),
                update_map_view.after(load_viewed_map),
                update_map_screen_image.after(update_map_view),
                update_map_screen_markers
                    .after(crate::hud::widescan_tracking::WideScanTrackingSet)
                    .after(MapRouteChartSet),
                update_map_widescan_dots.after(update_map_view),
                update_map_placed_markers.after(update_map_view),
                update_map_self_marker.after(MapRouteChartSet),
                animate_map_self_marker,
                update_map_panel,
                update_map_marker_menu,
                update_map_side_menu.after(MapRouteChartSet),
                update_map_route_chart_layers.after(MapRouteChartSet),
                publish_stop_tracking_prompt,
                update_map_no_map_stamp.after(crate::minimap::retail::MapOwnershipSet),
            ),
        );
    }
}

/// The panel width, `scale` times the shared panel width. The reference Map
/// menu, Markers list and Wide Scan list are each one shared width wide.
fn panel_width(scale: f32) -> Val {
    style::space::PANEL_WIDTH.times(scale).val()
}

/// A hidden map menu window at the shared panel width.
fn panel_frame() -> (
    Node,
    BackgroundColor,
    (BorderColor, crate::hud::chrome::PanelChrome),
) {
    let (mut n, bg, bd) = crate::hud::chrome::menu_frame();
    n.width = panel_width(1.0);
    n.display = Display::None;
    // The title stands on the top rule; the margin keeps it clear of the top
    // row.
    n.margin = UiRect::top(style::space::TITLE_PROTRUSION.val());
    (n, bg, bd)
}

/// Retail anchors the Wide Scan roster on the left screen edge; the other
/// submodes keep the panel top-right (vanilla reference, kuluu-lf42).
fn panel_region(mode: MapSubMode) -> HudRegion {
    if mode == MapSubMode::WideScan {
        HudRegion::LeftStack
    } else if mode == MapSubMode::ChangeMap {
        // The reference lists the picker at the lower left, over the chat log.
        HudRegion::AboveChat
    } else {
        HudRegion::RightMenus
    }
}

/// Rows in the reusable panel pool — sized for the Change Map zone list, the
/// longest submode list.
pub const PANEL_ROWS: usize = 24;
/// Rows the reference Change Map list shows at once.
const CHANGE_MAP_VISIBLE_ROWS: usize = 5;
/// The Change Map list is wider than the other panels: the reference keeps the
/// longest area name and its short name on one line, in about three and a
/// quarter panel widths.
const CHANGE_MAP_WIDTH_SCALE: f32 = 3.25;
/// Rows the reference Wide Scan list shows at once.
const WIDESCAN_VISIBLE_ROWS: usize = 10;

/// Rows one page of the submode list shows, and so how far left and right
/// move its cursor.
pub fn visible_rows(mode: MapSubMode) -> usize {
    match mode {
        MapSubMode::WideScan => WIDESCAN_VISIBLE_ROWS,
        MapSubMode::ChangeMap => CHANGE_MAP_VISIBLE_ROWS,
        _ => PANEL_ROWS,
    }
}
/// Marker slots the reference Markers list shows on one page.
pub const MARKER_SLOT_ROWS: usize = 10;
/// Marker pages. The reference turns between them with left and right.
pub const MARKER_PAGES: usize = 2;
/// Slot icon colour of each marker page: crimson on the first, green on the
/// second, as the reference draws them.
const MARKER_PAGE_ICONS: [Color; MARKER_PAGES] =
    [Color::srgb_u8(128, 46, 96), Color::srgb_u8(60, 146, 40)];
/// A slot with a marker lights its icon: the page colour mixed this far
/// toward white.
const MARKER_LIT_MIX: f32 = 0.6;
/// The caret after the name being typed into a slot row.
const MARKER_NAME_CARET: &str = "|";

const TRACKED_MARKER_PX: f32 = 14.0;
const TRACKED_MARKER_RING_PX: f32 = 2.0;

/// Distinct color for the currently tracked (0x0F5) target, kept clear of the
/// per-kind list palette and the minimap's target/lock colors.
pub(crate) const TRACKED_MARKER_COLOR: Color = Color::srgb(1.0, 0.30, 0.95);

/// The reference draws each Wide Scan hit as a small filled dot about 0.56% of the
/// viewport height across (4 px on a 720-line frame).
const WIDESCAN_DOT_PX: f32 = 4.0;

/// The reference marks the Wide Scan list's selected entry with an orange
/// crosshair centred on the entity. Each arm is about 16% of the viewport height
/// long (114 px on a 720-line frame) and darkens toward its end.
const WIDESCAN_CURSOR_CROSS_SPAN_PX: f32 = 114.0;
const WIDESCAN_CURSOR_CROSS_THICKNESS_PX: f32 = 2.0;
const WIDESCAN_CURSOR_COLOR: Color = Color::srgb_u8(223, 93, 24);
const WIDESCAN_CURSOR_END_COLOR: Color = Color::srgb_u8(86, 44, 15);

/// The Map screen's four sub-modes. Retail opens on a floating command submenu
/// (Markers / Wide Scan / Change Map); selecting a row drills into that mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MapSubMode {
    #[default]
    Command,
    WideScan,
    Markers,
    ChangeMap,
}

impl MapSubMode {
    /// Display name shown in the top-left title and the top-right panel header.
    pub fn title(self) -> &'static str {
        match self {
            MapSubMode::Command => "Map",
            MapSubMode::WideScan => "Wide Scan",
            MapSubMode::Markers => "Markers",
            MapSubMode::ChangeMap => "Change Map",
        }
    }
}

/// The command submenu rows, in reference order (unverified lead). Confirm on each drills into the
/// matching submode.
/// The actions offered for a chosen Wide Scan row, in menu order. The
/// reference shows them in the side menu in place of the Map commands.
pub const WIDESCAN_ACTIONS: [&str; 2] = ["Track", "Remote Scan"];

pub const COMMAND_ROWS: [(&str, MapSubMode); 3] = [
    ("Markers", MapSubMode::Markers),
    ("Wide Scan", MapSubMode::WideScan),
    ("Change Map", MapSubMode::ChangeMap),
];

/// What a slot menu row does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlotMenuAction {
    /// Dim on a slot with no marker; Confirm does nothing.
    Mark,
    /// Start placing the slot's marker.
    Place,
    ChangeName,
    /// Centre the map on the slot's marker.
    Check,
    /// Remove the slot's marker and keep its name.
    Delete,
}

/// The slot menu of a slot with no marker, in reference order.
pub const EMPTY_SLOT_MENU: [(&str, SlotMenuAction); 3] = [
    ("Mark", SlotMenuAction::Mark),
    ("Markers", SlotMenuAction::Place),
    ("Change Name", SlotMenuAction::ChangeName),
];

/// The slot menu of a slot with a marker, in reference order.
pub const PLACED_SLOT_MENU: [(&str, SlotMenuAction); 3] = [
    ("Check", SlotMenuAction::Check),
    ("Delete", SlotMenuAction::Delete),
    ("Change Name", SlotMenuAction::ChangeName),
];

/// The slot menu rows for a slot with or without a marker.
pub fn slot_menu(placed: bool) -> &'static [(&'static str, SlotMenuAction); 3] {
    if placed {
        &PLACED_SLOT_MENU
    } else {
        &EMPTY_SLOT_MENU
    }
}

/// Marker slots per map: ten on each marker page.
pub const MARKER_SLOTS: usize = MARKER_SLOT_ROWS * MARKER_PAGES;

/// One Markers list slot. A slot can hold a name without a marker: Change
/// Name on an empty slot names it, and Delete removes the marker but keeps
/// the name. Rendered on both the full-screen map and the minimap; persisted
/// per character + zone by the client's marker store.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct MapMarker {
    /// Where the marker stands. `None` for a named slot with no marker.
    #[serde(default)]
    pub world: Option<kuluu_snapshot::Vec3>,
    pub label: String,
    /// The slot in the Markers list. Markers saved before the list had slots
    /// carry none and fill the free slots in their saved order.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot: Option<u8>,
}

impl MapMarker {
    /// A marker at `world` with no slot of its own.
    pub fn at(world: kuluu_snapshot::Vec3, label: impl Into<String>) -> Self {
        Self {
            world: Some(world),
            label: label.into(),
            slot: None,
        }
    }
}

/// Placed markers keyed by zone id. Owned here (viewer-core) so both surfaces
/// render them; the client's `marker_store` loads/saves this to disk.
#[derive(Resource, Default)]
pub struct MapMarkers {
    pub by_zone: HashMap<u16, Vec<MapMarker>>,
    /// Event landmarks per zone by landmark slot, apart from the user slots.
    pub landmarks: HashMap<u16, Vec<MapMarker>>,
}

impl MapMarkers {
    pub fn for_zone(&self, zone: u16) -> &[MapMarker] {
        self.by_zone.get(&zone).map(|v| v.as_slice()).unwrap_or(&[])
    }

    /// The zone's Markers list: each marker in its own slot, then the markers
    /// without a slot in the free slots in order. Markers past the last slot
    /// are not listed.
    pub fn slots(&self, zone: u16) -> [Option<&MapMarker>; MARKER_SLOTS] {
        let mut slots = [None; MARKER_SLOTS];
        let markers = self.for_zone(zone);
        for marker in markers {
            let slot = marker.slot.map(usize::from);
            if let Some(slot) = slot.filter(|&s| s < MARKER_SLOTS && slots[s].is_none()) {
                slots[slot] = Some(marker);
            }
        }
        let mut unslotted = markers.iter().filter(|m| m.slot.is_none());
        for slot in &mut slots {
            if slot.is_none() {
                *slot = unslotted.next();
            }
        }
        slots
    }

    /// Replaces what `slot` of the zone's list holds. Every listed marker
    /// takes the slot it lists in, so markers without a slot keep their
    /// place.
    pub fn set_slot(&mut self, zone: u16, slot: usize, marker: Option<MapMarker>) {
        let mut listed = self.slots(zone).map(|m| m.cloned());
        if let Some(held) = listed.get_mut(slot) {
            *held = marker;
        }
        let zone_markers = self.by_zone.entry(zone).or_default();
        zone_markers.clear();
        for (index, held) in listed.into_iter().enumerate() {
            if let Some(mut held) = held {
                held.slot = u8::try_from(index).ok();
                zone_markers.push(held);
            }
        }
    }
}

/// Bespoke Map-screen state, disjoint from the generic `MenuStack` (the Map is a
/// gated full-screen surface like the item/equipment screens). The stack only
/// carries `MenuKind::Map`; the submode + per-submode cursor live here.
#[derive(Resource, Default)]
pub struct MapScreenState {
    pub mode: MapSubMode,
    pub cursor: usize,
    /// The command submenu's cursor, parked while a submode owns `cursor` and
    /// restored on back-out so leaving Wide Scan lands back on the Wide Scan
    /// row (the generic `MenuStack` gets this per-level; this bespoke state
    /// mirrors it, kuluu-xavp).
    pub command_cursor: usize,
    /// Markers placement cursor, in map UV (0..1). `None` while the slot list
    /// holds the arrows.
    pub map_cursor: Option<Vec2>,
    /// The Markers page the slot list shows.
    pub marker_page: usize,
    /// The party page the Markers list shows; `None` shows `marker_page`.
    pub party_page: Option<usize>,
    /// Party members held by the open-time snapshot.
    pub party_rows: usize,
    /// The slot list cursor, parked while the command menu owns `cursor`.
    /// The reference keeps it when the list closes.
    pub marker_cursor: usize,
    /// The slot menu shows beside the cursor slot.
    pub marker_menu_open: bool,
    /// The slot menu cursor. The reference keeps it from one slot menu to
    /// the next, for both kinds of slot.
    pub marker_menu_cursor: usize,
    /// The (zone, map_index) the image shows. `None` = the live zone, index 0;
    /// `Some` = a Change Map override.
    pub viewed: Option<(u16, u8)>,
    /// The name being typed into the cursor slot's row, after placement or
    /// from Change Name.
    pub marker_entry: Option<String>,
    /// Map magnification. At 1.0 the map image is as wide as the window.
    /// Independent of the minimap zoom.
    pub zoom: MapZoom,
    /// The world XZ point drawn at [`MAP_FOCUS_ANCHOR`]. `None` takes the local
    /// player on the next view update. The view update stores the clamped
    /// point back, so a zoom after a clamp does not return to the player.
    pub focus: Option<Vec2>,
    /// An event script opened this map; the open-edge reset leaves it as set.
    pub event_view: bool,
    /// The window shows the live zone's route chart
    /// ([`crate::minimap::retail::ZoneMapKind::RouteChart`]): the whole chart
    /// with no position, markers or command menu.
    pub route_chart: bool,
    pub event_selection: Option<EventMapSelection>,
    /// The player's map zoom while an event view overrides it. The event view
    /// ends by restoring it.
    pub zoom_before_event: Option<MapZoom>,
    /// The first row of the Wide Scan list, which scrolls only when the cursor
    /// leaves the page.
    pub list_view: ListViewport,
    /// The cursor on [`WIDESCAN_ACTIONS`] after the player chooses a Wide Scan
    /// row. `None` while the list owns `cursor`.
    pub widescan_action: Option<usize>,
    /// The cursor on [`STOP_TRACKING_ROWS`] while the stop-tracking prompt is
    /// up over the command menu. `None` otherwise.
    pub stop_tracking_prompt: Option<usize>,
    /// The Change Map page showing, with the pages and cursors it opened from.
    pub change_page: ChangeMapPage,
    pub change_stack: Vec<(ChangeMapPage, usize)>,
}

/// Map magnification inside the limits observed in the reference player map.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MapZoom(f32);

impl MapZoom {
    pub const MIN: f32 = 1.0;
    pub const MAX: f32 = 4.0;
    /// The magnification of the first map opened in a session.
    pub const DEFAULT: f32 = 2.0;
    /// The November event map draws 4.375 screen pixels per sheet pixel at 1280-wide.
    /// See `docs/bastok-opening-map-observations.md`.
    pub const EVENT: f32 = 1.75;
    /// Change per second while a zoom key is held: 0.04 per frame at 30 FPS.
    pub const RATE_PER_SEC: f32 = 1.2;

    pub fn get(self) -> f32 {
        self.0
    }

    /// Per-character map magnification uses thousandths of the window-fit scale.
    pub fn from_thousandths(value: u16) -> Self {
        Self((f32::from(value) / 1000.0).clamp(Self::MIN, Self::MAX))
    }

    pub fn thousandths(self) -> u16 {
        (self.0 * 1000.0).round() as u16
    }

    /// The whole map in the window.
    pub fn fit() -> Self {
        Self(Self::MIN)
    }

    /// Hold a zoom key for `secs`. `direction` is positive to zoom in.
    pub fn hold(&mut self, direction: f32, secs: f32) {
        self.0 =
            (self.0 + direction.signum() * Self::RATE_PER_SEC * secs).clamp(Self::MIN, Self::MAX);
    }
}

impl Default for MapZoom {
    fn default() -> Self {
        Self(Self::DEFAULT)
    }
}

/// Map pan rate while a pan key is held, as a share of the window width per
/// reference frame. The reference moved the image 15 px per frame on a 1280-wide window, about 1.2% of the width
/// (60 px in 4 frames, 90 px in 6, 225 px in 15) at three zoom levels, so the
/// rate is a fixed screen distance, not a fixed world distance.
pub const MAP_PAN_WINDOW_PER_FRAME: f32 = 15.0 / 1280.0;

/// Reference frames per second that the pan and zoom rates count in.
const MAP_PAN_FRAMES_PER_SEC: f32 = 30.0;

/// The world offset the map focus moves in `secs` while a pan key is held.
/// `dir` is the held direction, x right and y up, each axis -1, 0 or 1.
/// `window_width` is the world width the map window shows. Screen up is
/// toward smaller world z, as the map image's rows run.
pub fn map_pan_offset(dir: Vec2, secs: f32, window_width: f32) -> Vec2 {
    let step = MAP_PAN_WINDOW_PER_FRAME * MAP_PAN_FRAMES_PER_SEC * secs * window_width;
    Vec2::new(dir.x, -dir.y) * step
}

/// Where the focus point draws, as a share of the window from its top left.
/// The November map view uses 200 out of 512 horizontal units and the vertical midpoint.
pub const MAP_FOCUS_ANCHOR: Vec2 = Vec2::new(200.0 / 512.0, 0.5);

/// Image and backdrop alpha of a map that hides the world: an event map and a
/// route chart. Linear-light equivalents fitted to the Bastok event frames
/// (`docs/bastok-opening-map-observations.md`). The reference airship and ferry
/// charts give the same effective coverage of about 0.2 over black
/// (artifacts/survey-67d9-p9/map1_ref.png against map file 5470).
const OPAQUE_MAP_ALPHAS: (f32, f32) = (0.408, 0.909);

/// The reference shows the whole zone map while the Wide Scan list is open
/// (artifacts/implement-b978-w39/wide-scan/pair_two_down.png). The player's zoom stays.
fn drawn_map_zoom(state: &MapScreenState) -> f32 {
    if state.mode == MapSubMode::WideScan {
        MapZoom::MIN
    } else {
        state.zoom.get()
    }
}

/// Window height over width when the map surface has no layout yet.
const MAP_FALLBACK_ASPECT: f32 = 9.0 / 16.0;

impl MapScreenState {
    /// Reset to the default command submenu (Map open / logout). The zoom
    /// stays: the reference reopens the map at the zoom it was closed with.
    pub fn reset(&mut self) {
        *self = Self {
            zoom: self.zoom_before_event.unwrap_or(self.zoom),
            ..Self::default()
        };
    }

    /// The marker slot under the Markers list cursor.
    pub fn marker_slot(&self) -> usize {
        (self.marker_page % MARKER_PAGES) * MARKER_SLOT_ROWS + self.cursor % MARKER_SLOT_ROWS
    }

    /// The help bar's title cell for the open submode, when the submode
    /// names it. The reference leaves the cell blank while a marker is being
    /// placed.
    pub fn help_title(&self) -> Option<&'static str> {
        if self.route_chart {
            return Some("");
        }
        match self.mode {
            MapSubMode::WideScan => Some(MapSubMode::WideScan.title()),
            MapSubMode::ChangeMap => Some(crate::hud::map_change::SEARCH_BY_AREA_TITLE),
            MapSubMode::Markers if self.map_cursor.is_some() && self.marker_entry.is_none() => {
                Some("")
            }
            MapSubMode::Markers => Some(MapSubMode::Markers.title()),
            MapSubMode::Command => None,
        }
    }

    fn displayed_zone(&self, live_zone: Option<u16>) -> Option<u16> {
        self.viewed.map(|(zone, _)| zone).or(live_zone)
    }

    /// Name of the zone whose map is shown, for the help bar.
    pub fn viewed_zone_name(
        &self,
        live_zone: Option<u16>,
        resolver: &ZoneNameResolver,
    ) -> Option<String> {
        let zone = self.displayed_zone(live_zone)?;
        (resolver.0)(zone).map(|name| name.replace('_', " "))
    }

    /// The `(zone, index)` being previewed via Change Map, or `None` when the
    /// map shows the live zone's floor 0 (the minimap's own image). Used to gate
    /// the on-demand viewed-map loader and to suppress live entity markers.
    pub fn viewed_override(&self, live_zone: u16) -> Option<(u16, u8)> {
        self.viewed.filter(|&(z, i)| (z, i) != (live_zone, 0))
    }
}

/// The Change Map preview image + calibration for a non-live `(zone, index)`,
/// loaded on demand so the live `MinimapState` is never disturbed (kuluu-ziru).
#[derive(Resource, Default)]
pub struct ViewedMap {
    pub key: Option<(u16, u8)>,
    pub image: Option<Handle<Image>>,
    pub aabb: Option<crate::minimap::MinimapAabb>,
}

/// The Map screen's own visible AABB, computed from the map zoom and focus,
/// independent of the minimap widget (which keeps its own zoom).
#[derive(Resource, Default)]
pub struct MapView {
    pub visible_aabb: Option<crate::minimap::MinimapAabb>,
    /// The whole map image, which the grid cells divide.
    pub full_aabb: Option<crate::minimap::MinimapAabb>,
}

/// The world window the map surface shows. The image keeps one scale on both
/// axes: its width fills the window at zoom 1.0. `focus` draws at
/// [`MAP_FOCUS_ANCHOR`] unless that would show past the image edge; then the
/// window stops at the edge. `aspect` is window height over width.
pub fn map_visible_window(
    full: crate::minimap::MinimapAabb,
    focus: Vec2,
    zoom: f32,
    aspect: f32,
) -> crate::minimap::MinimapAabb {
    let span = full.max - full.min;
    let shown = Vec2::new(1.0 / zoom, (aspect / zoom).min(1.0));
    let focus_uv = (focus - full.min) / span;
    let min_uv = (focus_uv - MAP_FOCUS_ANCHOR * shown).clamp(Vec2::ZERO, Vec2::ONE - shown);
    let min = full.min + min_uv * span;
    crate::minimap::MinimapAabb {
        min,
        max: min + shown * span,
    }
}

/// Recompute the Map screen's visible AABB each frame it's open.
#[allow(clippy::too_many_arguments)]
pub(crate) fn update_map_view(
    mode: Res<InputMode>,
    mut map_state: ResMut<MapScreenState>,
    q_root: Query<&ComputedNode, With<MapScreenRoot>>,
    minimap_state: Res<MinimapState>,
    minimap_mode: Res<MinimapMode>,
    viewed: Res<ViewedMap>,
    scene_state: Res<SceneState>,
    q_self: Query<&Transform, With<IsSelf>>,
    mut map_view: ResMut<MapView>,
) {
    if !map_open(&mode) {
        return;
    }
    let live_zone = scene_state.snapshot.zone_id.unwrap_or(0);
    let foreign = map_state.viewed_override(live_zone);
    let full = if foreign.is_some() {
        viewed.aabb
    } else {
        minimap_state.active_aabb(*minimap_mode)
    };
    map_view.full_aabb = full;
    if foreign.is_some() && !map_state.event_view {
        map_view.visible_aabb = full;
        return;
    }
    let Some(full) = full else {
        map_view.visible_aabb = None;
        return;
    };
    let aspect = q_root
        .single()
        .ok()
        .map(|node| node.size())
        .filter(|size| size.x > 0.0 && size.y > 0.0)
        .map_or(MAP_FALLBACK_ASPECT, |size| size.y / size.x);
    if map_state.route_chart {
        // The reference fits the chart to the window width from its top
        // edge, wherever the player stands, and keeps no focus.
        map_view.visible_aabb = Some(map_visible_window(full, full.min, MapZoom::MIN, aspect));
        return;
    }
    let focus = map_state
        .focus
        .or_else(|| {
            if foreign.is_some() {
                return None;
            }
            let player = q_self.single().ok()?;
            Some(Vec2::new(player.translation.x, player.translation.z))
        })
        .unwrap_or((full.min + full.max) * 0.5);
    let visible = map_visible_window(full, focus, drawn_map_zoom(&map_state), aspect);
    let held = visible.min + MAP_FOCUS_ANCHOR * (visible.max - visible.min);
    if map_state.focus != Some(held) {
        map_state.focus = Some(held);
    }
    map_view.visible_aabb = Some(visible);
}

/// Map-screen dot store, disjoint from the minimap widget's `MinimapDots`; both
/// drive `overlay::sync_marker_layer` over their own entity set.
#[derive(Resource, Default)]
pub struct MapScreenDots {
    pub by_id: HashMap<u32, Entity>,
}

impl MapScreenDots {
    pub fn clear_for_logout(&mut self) {
        self.by_id.clear();
    }
}

/// Wide-scan result dots keyed by the entry's `act_index`, disjoint from
/// `MapScreenDots` (live entities, keyed by unique_no) so the two layers never
/// collide over keys or stale-sweep each other's nodes.
#[derive(Resource, Default)]
pub struct MapWidescanDots {
    pub by_index: HashMap<u16, Entity>,
}

#[derive(Component)]
pub struct MapScreenRoot;

#[derive(Component)]
pub struct MapScreenImage;

#[derive(Component)]
pub struct MapScreenOverlayLayer;

/// The blank NO MAP parchment drawn over the map image, under the markers.
#[derive(Component)]
pub struct MapNoMapStamp;

#[derive(Component)]
pub struct MapGridLabel;

/// The node that places the [`MapGridLabel`] under the help bar. The Wide Scan
/// list stands at the same corner, so the label moves clear of it.
#[derive(Component)]
pub struct MapGridAnchor;

#[derive(Component)]
pub struct MapTrackedMarker;

#[derive(Component)]
pub struct MapWidescanDot;

#[derive(Component)]
pub struct MapWidescanCursorMarker;

#[derive(Component)]
pub struct MapPlaceCursor;

#[derive(Component, Clone, Copy)]
pub struct MapPlacedMarker {
    pub slot: usize,
}

#[derive(Component, Clone, Copy)]
pub struct MapPlacedLabel {
    pub slot: usize,
}

#[derive(Component)]
pub struct MapPanelRoot;

#[derive(Component)]
pub struct MapPanelTitle;

#[derive(Component)]
pub struct MapScrollTrack;

#[derive(Component)]
pub struct MapScrollThumb;

/// The parent Map menu that stays open top-right while the Wide Scan list
/// has focus at the left edge.
#[derive(Component)]
pub struct MapSideMenuRoot;

/// One pooled row of the side menu. Its text and colour follow
/// [`side_menu_rows`].
#[derive(Component, Clone, Copy)]
pub struct MapSideMenuRow {
    pub slot: usize,
}

/// The Map screen is on top of the menu stack.
pub fn map_open(mode: &InputMode) -> bool {
    matches!(
        mode,
        InputMode::Menu(stack) if stack.current().map(|l| l.kind) == Some(MenuKind::Map)
    )
}

/// One wide-scan list row for display, in the server's reply order. Shared by the
/// renderer and the client's confirm handler so the cursor index and the
/// `WidescanTrack(act_index)` it fires stay in lockstep.
#[derive(Debug, Clone, PartialEq)]
pub struct WidescanRow {
    pub act_index: u16,
    pub label: String,
    pub color: Color,
}

/// Build the wide-scan rows from the snapshot in the order the server sent
/// them, colored by kind. The reference lists the entries in that order, which
/// for the server's NPC list is ascending target index: Northern San d'Oria
/// starts Nonterene (1), Guilerme (5), Bacherume (6). Names come from the entry itself
/// (server `sName` or the session's zone NPC-name DAT enrichment), then the
/// local entity keyed on `act_index`, then a generic kind label — except CHAR
/// entries, which the reference hides (unverified lead) entirely when unnamed (research/XiPackets
/// world/server/0x00F4; `widescan_entry_hidden`).
pub fn widescan_rows(snap: &SceneSnapshot) -> Vec<WidescanRow> {
    let mut entries: Vec<_> = snap
        .widescan
        .entries
        .iter()
        .filter(|e| !widescan_entry_hidden(e, snap))
        .collect();
    // The reference lists the creatures first and every other entry after them,
    // each group in reply order.
    entries.sort_by_key(|e| e.kind != ffxi_proto::map::tracking::kind::MOB);
    entries
        .into_iter()
        .map(|e| {
            let name = if !e.name.is_empty() {
                e.name.clone()
            } else {
                snap.entities
                    .iter()
                    .find(|ent| ent.act_index == e.act_index)
                    .and_then(|ent| ent.name.clone())
                    .unwrap_or_else(|| widescan_kind_label(e.kind).to_string())
            };
            WidescanRow {
                act_index: e.act_index,
                // The reference rows carry no level.
                label: name,
                // The reference lists NPC and mob rows in the ordinary list white.
                color: theme::TEXT,
            }
        })
        .collect()
}

/// Retail hides a CHAR-typed entry with no name — no list row, no map dot
/// (research/XiPackets world/server/0x00F4 `Type` note). Shared by the row
/// builder and the dot layer so the two surfaces never disagree.
fn widescan_entry_hidden(e: &kuluu_snapshot::WidescanEntry, snap: &SceneSnapshot) -> bool {
    e.kind == ffxi_proto::map::tracking::kind::CHAR
        && e.name.is_empty()
        && !snap
            .entities
            .iter()
            .any(|ent| ent.act_index == e.act_index && ent.name.is_some())
}

/// Generic row label for an entry the server didn't name and the client hasn't
/// spawned, by the packed `Type` (0x0f4_tracking_list: 0 char, 1 npc, 2 mob;
/// CHAR never reaches here — unnamed CHAR entries are hidden).
fn widescan_kind_label(kind: u8) -> &'static str {
    match kind {
        1 => "NPC",
        2 => "Mob",
        _ => "Unknown",
    }
}

/// The tracked (0x0F5) entity's world position: the live entity transform when
/// spawned, else the raw stream coords. 0x0F5 carries raw LSB values (y =
/// height, z = the second horizontal axis; ffxi-proto decode/widescan.rs
/// WidescanPos), so they swap into the wire convention `ffxi_to_bevy` expects.
/// Shared by the map's tracked marker and the compass track pointer.
pub(crate) fn tracked_world(
    tracked: Option<kuluu_snapshot::WidescanTracked>,
    lookup_local: impl Fn(u16) -> Option<Vec3>,
) -> Option<Vec3> {
    let t = tracked?;
    Some(lookup_local(t.act_index).unwrap_or_else(|| {
        kuluu_render_core::coords::ffxi_to_bevy(kuluu_snapshot::Vec3 {
            x: t.x,
            y: t.z,
            z: t.y,
        })
    }))
}

/// World position of a wide-scan entry. `rel_x`/`rel_z` are LSB's two
/// horizontal deltas (internal x/z; wire x/y after the movement-decode axis
/// swap, see `ffxi-proto decode/movement.rs`), applied to the self transform.
pub fn widescan_dot_world(self_world: Vec3, rel_x: i16, rel_z: i16) -> Vec3 {
    self_world
        + kuluu_render_core::coords::ffxi_to_bevy(kuluu_snapshot::Vec3 {
            x: rel_x as f32,
            y: rel_z as f32,
            z: 0.0,
        })
}

/// The world XZ point of a Wide Scan entry, from the snapshot: the spawned
/// entity's position, else the entry's offset from the local player. The
/// map focuses this point when the player chooses the row.
pub fn widescan_entry_focus(snap: &SceneSnapshot, act_index: u16) -> Option<Vec2> {
    let world = match snap.entities.iter().find(|e| e.act_index == act_index) {
        Some(ent) => kuluu_render_core::coords::ffxi_to_bevy(ent.pos),
        None => {
            let me = snap
                .entities
                .iter()
                .find(|e| Some(e.id) == snap.self_char_id)?;
            let entry = snap
                .widescan
                .entries
                .iter()
                .find(|e| e.act_index == act_index)?;
            widescan_dot_world(
                kuluu_render_core::coords::ffxi_to_bevy(me.pos),
                entry.rel_x,
                entry.rel_z,
            )
        }
    };
    Some(Vec2::new(world.x, world.z))
}

/// The prompt the reference asks when Wide Scan is chosen while tracking.
pub const STOP_TRACKING_PROMPT: &str =
    "Stop tracking current target and proceed with wide area scan?";
/// The prompt's choices, Yes then No. The cursor opens on No, as in the reference.
pub const STOP_TRACKING_ROWS: [&str; 2] = ["Yes", "No"];
pub const STOP_TRACKING_DEFAULT: usize = 1;

/// The side menu's list. The Map commands show with the cursor on the
/// command under it, or on the open submode while a list holds input. A
/// chosen Wide Scan row replaces them with its actions.
fn side_menu_list(state: &MapScreenState) -> MenuList {
    let (labels, cursor, focused): (Vec<&str>, usize, bool) = match state.widescan_action {
        Some(cursor) => (WIDESCAN_ACTIONS.to_vec(), cursor, true),
        None => {
            let open = state.mode == MapSubMode::Command;
            let cursor = if open {
                state.cursor
            } else {
                COMMAND_ROWS
                    .iter()
                    .position(|(_, mode)| *mode == state.mode)
                    .unwrap_or(0)
            };
            (COMMAND_ROWS.iter().map(|(l, _)| *l).collect(), cursor, open)
        }
    };
    // The reference draws the Map menu rows as pill buttons.
    MenuList {
        rows: labels.into_iter().map(MenuListRow::pill).collect(),
        cursor: Some(cursor),
        focused,
        ..default()
    }
}

/// Shows the stop-tracking question in the shared Yes | No window while the
/// map holds it. The command panel behind it stays as it was.
pub(crate) fn publish_stop_tracking_prompt(
    mode: Res<InputMode>,
    map_state: Res<MapScreenState>,
    mut prompt: ResMut<crate::hud::yes_no_prompt::YesNoPrompt>,
) {
    let want = map_open(&mode)
        .then_some(map_state.stop_tracking_prompt)
        .flatten()
        .map(|cursor| (STOP_TRACKING_PROMPT.to_string(), cursor));
    match want {
        Some(want) => {
            if prompt.0.as_ref() != Some(&want) {
                prompt.0 = Some(want);
            }
        }
        // Another feature may own the prompt; clear only this question.
        None => {
            if prompt
                .0
                .as_ref()
                .is_some_and(|(text, _)| text == STOP_TRACKING_PROMPT)
            {
                prompt.0 = None;
            }
        }
    }
}

/// First pooled row index of the scroll window: the cursor never sits lower
/// than the window's middle row, so it cannot scroll under the fixed panel's
/// clipped bottom edge even when wrapped two-line rows shrink how many of the
/// `PANEL_ROWS` actually fit (kuluu-pfpt). The list end shows fewer trailing
/// rows instead of pinning a full window.
fn panel_scroll_start(cursor: usize, visible: usize) -> usize {
    cursor.saturating_sub(visible / 2)
}

/// A rendered panel row: text, color, and whether the cursor is on it.
struct PanelRow {
    text: String,
    /// Text at the row's right edge, such as a count or a short name.
    detail: String,
    color: Color,
    is_cursor: bool,
    /// The slot icon colour of a marker slot row.
    slot_icon: Option<Color>,
    /// A row of a party page: a pill even without an icon, and a square icon.
    party: bool,
}

/// Build the top-right panel's title and rows for the current submode. Kept
/// pure (no ECS) so the row count / cursor logic can be unit-tested.
fn panel_rows(
    state: &MapScreenState,
    snap: &SceneSnapshot,
    slots: &[Option<&MapMarker>],
    catalog: &ChangeMapCatalog,
    party: &[crate::hud::map_party_markers::PartyPin],
) -> Vec<PanelRow> {
    let cursor = state.cursor;
    match state.mode {
        MapSubMode::Command => COMMAND_ROWS
            .iter()
            .enumerate()
            .map(|(i, (label, _))| PanelRow {
                text: label.to_string(),
                detail: String::new(),
                color: theme::TEXT,
                is_cursor: i == cursor,
                slot_icon: None,
                party: false,
            })
            .collect(),
        MapSubMode::WideScan => {
            let rows = widescan_rows(snap);
            if rows.is_empty() {
                return vec![PanelRow {
                    text: "(no targets in range)".to_string(),
                    detail: String::new(),
                    color: theme::MUTED,
                    is_cursor: false,
                    slot_icon: None,
                    party: false,
                }];
            }
            rows.into_iter()
                .enumerate()
                .map(|(i, r)| PanelRow {
                    text: r.label,
                    detail: String::new(),
                    color: r.color,
                    is_cursor: i == cursor,
                    slot_icon: None,
                    party: false,
                })
                .collect()
        }
        MapSubMode::Markers if state.party_page.is_some() => {
            crate::hud::map_party_markers::party_page_rows(party, state)
                .into_iter()
                .map(|row| PanelRow {
                    text: row.name,
                    detail: String::new(),
                    color: theme::TEXT,
                    is_cursor: row.is_cursor,
                    slot_icon: row.icon,
                    party: true,
                })
                .collect()
        }
        MapSubMode::Markers => {
            // The reference list always shows the ten slots of its page;
            // unused slots have no text (docs/feature-census-october-map.json
            // map-02). A slot with a marker lights its icon. The name being
            // typed shows in the cursor slot with a caret, and the icon lights
            // as soon as the marker is fixed.
            let page = state.marker_page % MARKER_PAGES;
            let icon = MARKER_PAGE_ICONS[page];
            (0..MARKER_SLOT_ROWS)
                .map(|i| {
                    let is_cursor = i == cursor;
                    let held = slots.get(page * MARKER_SLOT_ROWS + i).copied().flatten();
                    let typing = state.marker_entry.as_ref().filter(|_| is_cursor);
                    let lit = held.is_some_and(|m| m.world.is_some())
                        || (typing.is_some() && state.map_cursor.is_some());
                    PanelRow {
                        text: match typing {
                            Some(entry) => format!("{entry}{MARKER_NAME_CARET}"),
                            None => held.map(|m| list_name(&m.label)).unwrap_or_default(),
                        },
                        detail: String::new(),
                        color: theme::TEXT,
                        is_cursor,
                        slot_icon: Some(if lit {
                            icon.mix(&Color::WHITE, MARKER_LIT_MIX)
                        } else {
                            icon
                        }),
                        party: false,
                    }
                })
                .collect()
        }
        MapSubMode::ChangeMap => change_map_rows(state.change_page, catalog, &snap.key_items)
            .into_iter()
            .enumerate()
            .map(|(i, row)| PanelRow {
                text: row.label,
                detail: row.detail,
                color: theme::TEXT,
                is_cursor: i == cursor,
                slot_icon: None,
                party: false,
            })
            .collect(),
    }
}

/// Fill the catalog once the map DLL resolves, and again if the DAT root is
/// re-pointed — `insert_dat_roots` re-inserts `MinimapDatRoot` and a fresh
/// `MapCalibration`, so `ensure_dll` reloads from the new install.
pub(crate) fn refresh_change_map_catalog(
    dat_root: Option<Res<crate::minimap::retail::MinimapDatRoot>>,
    calib: Option<ResMut<crate::minimap::retail::MapCalibration>>,
    mut catalog: ResMut<ChangeMapCatalog>,
) {
    // Without the minimap DAT backend there is no catalog to list.
    let (Some(dat_root), Some(mut calib)) = (dat_root, calib) else {
        return;
    };
    let root_changed = dat_root.is_changed();
    if !catalog.is_empty() && !root_changed {
        return;
    }
    if root_changed {
        *catalog = ChangeMapCatalog::default();
    }
    let Some(root) = dat_root.0.as_ref() else {
        return;
    };
    let Some(dll) = calib.ensure_dll(root.root()) else {
        return;
    };
    *catalog = ChangeMapCatalog::from_dll(&dll).with_names(root);
}

pub(crate) fn spawn_map_screen(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let placeholder = crate::hud::item_ui::transparent_placeholder(&mut images);

    // Full-screen map surface (image + marker overlay + title), below the HUD
    // panels so chat and the command submenu draw over it.
    commands
        .spawn((
            InGameEntity,
            // The map is an event-opened window (MAPSCHEDULOR), not HUD chrome:
            // 0x67 HIDE_HUD only repositions the event-message boxes and sets
            // CompassDraw (research/XiEvents/OpCodes/0x0067.md), so a cutscene's
            // camera lock must not hide it — event 503 shows Ailevia's marker on
            // the map while the HUD stays hidden.
            MapScreenRoot,
            HudHideExempt,
            HudPlace::at(HudRegion::Window),
            BackgroundColor(Color::BLACK.with_alpha(MAP_BACKDROP_ALPHA)),
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                display: Display::None,
                // The map image is sized and offset to put the visible world
                // window on this box, so at any zoom but fit it overhangs it.
                overflow: Overflow::clip(),
                ..default()
            },
            ZIndex(style::WINDOW_Z - 2),
        ))
        .with_children(|root| {
            root.spawn((
                MapScreenImage,
                ImageNode {
                    image: placeholder,
                    color: Color::srgba(1.0, 1.0, 1.0, MAP_IMAGE_ALPHA),
                    // Stretch, not the Auto default: Bevy 0.19 draws Auto images
                    // aspect-fit centered inside the node, which detaches the
                    // picture from the percent-placed marker overlay (kuluu-y4ye).
                    image_mode: NodeImageMode::Stretch,
                    ..default()
                },
                Node {
                    position_type: PositionType::Absolute,
                    top: Val::ZERO,
                    left: Val::ZERO,
                    width: Val::Percent(100.0),
                    height: Val::Percent(100.0),
                    ..default()
                },
            ));
            spawn_no_map_stamp(root);
            root.spawn((
                MapScreenOverlayLayer,
                Node {
                    position_type: PositionType::Absolute,
                    top: Val::ZERO,
                    left: Val::ZERO,
                    width: Val::Percent(100.0),
                    height: Val::Percent(100.0),
                    ..default()
                },
            ))
            .with_children(|overlay_layer| {
                let half = TRACKED_MARKER_PX * 0.5;
                overlay_layer.spawn((
                    MapTrackedMarker,
                    Node {
                        position_type: PositionType::Absolute,
                        width: pt(TRACKED_MARKER_PX),
                        height: pt(TRACKED_MARKER_PX),
                        margin: UiRect {
                            left: pt(-half),
                            top: pt(-half),
                            ..default()
                        },
                        border: UiRect::all(pt(TRACKED_MARKER_RING_PX)),
                        display: Display::None,
                        border_radius: BorderRadius::MAX,
                        ..default()
                    },
                    BackgroundColor(TRACKED_MARKER_COLOR),
                    BorderColor::all(Color::WHITE),
                ));
                let whalf = WIDESCAN_CURSOR_CROSS_SPAN_PX * 0.5;
                let thalf = WIDESCAN_CURSOR_CROSS_THICKNESS_PX * 0.5;
                overlay_layer
                    .spawn((
                        MapWidescanCursorMarker,
                        Node {
                            position_type: PositionType::Absolute,
                            width: pt(WIDESCAN_CURSOR_CROSS_SPAN_PX),
                            height: pt(WIDESCAN_CURSOR_CROSS_SPAN_PX),
                            margin: UiRect {
                                left: pt(-whalf),
                                top: pt(-whalf),
                                ..default()
                            },
                            display: Display::None,
                            ..default()
                        },
                    ))
                    .with_children(|cross| {
                        cross.spawn((
                            Node {
                                position_type: PositionType::Absolute,
                                left: Val::ZERO,
                                top: Val::Percent(50.0),
                                width: Val::Percent(100.0),
                                height: pt(WIDESCAN_CURSOR_CROSS_THICKNESS_PX),
                                margin: UiRect {
                                    top: pt(-thalf),
                                    ..default()
                                },
                                ..default()
                            },
                            widescan_cursor_arm(LinearGradient::TO_RIGHT),
                        ));
                        cross.spawn((
                            Node {
                                position_type: PositionType::Absolute,
                                top: Val::ZERO,
                                left: Val::Percent(50.0),
                                height: Val::Percent(100.0),
                                width: pt(WIDESCAN_CURSOR_CROSS_THICKNESS_PX),
                                margin: UiRect {
                                    left: pt(-thalf),
                                    ..default()
                                },
                                ..default()
                            },
                            widescan_cursor_arm(LinearGradient::TO_BOTTOM),
                        ));
                    });
                spawn_self_marker(overlay_layer);
                spawn_placed_markers(overlay_layer);
            });
            root.spawn((
                MapGridAnchor,
                Node {
                    position_type: PositionType::Absolute,
                    // Under the help bar, which carries the map title.
                    top: style::space::BELOW_TOP_ROW.val(),
                    left: style::space::MARGIN.plus(style::space::GUTTER).val(),
                    ..default()
                },
            ))
            .with_children(|title| {
                title.spawn((
                    MapGridLabel,
                    Text::new(""),
                    style::text_font(13.0),
                    TextColor(theme::TEXT),
                ));
            });
        });

    // Top-right command / submode panel, above the map.
    let (mut n, bg, bd) = panel_frame();
    n.overflow = Overflow::clip_y();
    // The title row stands above the frame; let the clip reach it.
    n.overflow_clip_margin = OverflowClipMargin::padding_box().with_margin(14.0);
    commands
        .spawn((
            InGameEntity,
            // Same exemption as the map surface: the command panel belongs to the
            // event-opened window, not the HUD that 0x67 hides
            // (research/XiEvents/OpCodes/0x0067.md).
            MapPanelRoot,
            MenuList::default(),
            HudPlace::at(panel_region(MapSubMode::default())),
            HudHideExempt,
            n,
            bg,
            bd,
            ZIndex(style::WINDOW_Z),
        ))
        .with_children(|col| {
            crate::hud::chrome::spawn_title_row(col, |row| {
                style::spawn_title(row, MapPanelTitle, "Map");
            });
            menu_list::spawn_slots(col, PANEL_ROWS, |_, _| {});
            spawn_page_arrows(col);
            spawn_slot_menu(col);
            col.spawn(crate::hud::list_view::scrollbar_dock())
                .with_children(|dock| {
                    crate::hud::list_view::spawn_scrollbar(dock, MapScrollTrack, MapScrollThumb);
                });
        });

    let (n, bg, bd) = panel_frame();
    commands
        .spawn((
            InGameEntity,
            MapSideMenuRoot,
            MenuList::default(),
            HudPlace::at(HudRegion::RightMenus),
            HudHideExempt,
            n,
            bg,
            bd,
            ZIndex(style::WINDOW_Z),
        ))
        .with_children(|col| {
            crate::hud::chrome::spawn_title_row(col, |row| {
                style::spawn_title(row, (), MapSubMode::Command.title());
            });
            menu_list::spawn_slots(
                col,
                COMMAND_ROWS.len().max(WIDESCAN_ACTIONS.len()),
                |row, slot| {
                    row.insert(MapSideMenuRow { slot });
                },
            );
        });
}

/// One Wide Scan cursor arm: brightest at the crossing, darker at both ends.
fn widescan_cursor_arm(angle: f32) -> BackgroundGradient {
    LinearGradient {
        angle,
        stops: vec![
            ColorStop::percent(WIDESCAN_CURSOR_END_COLOR, 0.0),
            ColorStop::percent(WIDESCAN_CURSOR_COLOR, 50.0),
            ColorStop::percent(WIDESCAN_CURSOR_END_COLOR, 100.0),
        ],
        ..default()
    }
    .into()
}

/// Reset the submode to the command submenu on the rising edge of the Map
/// screen opening, so a fresh open always lands on Markers/Wide Scan/Change Map
/// rather than whatever submode the previous session left behind. A map that an
/// event opened keeps the state the event gave it.
pub(crate) fn reset_map_screen_on_open(
    mode: Res<InputMode>,
    mut state: ResMut<MapScreenState>,
    mut was_open: Local<bool>,
) {
    let open = map_open(&mode);
    if open && !*was_open && !state.event_view {
        state.reset();
    }
    if !open && state.event_view {
        // The event map closed by a route that did not reset the state: zone
        // change, disconnect or a menu close.
        state.leave_event_view();
    }
    *was_open = open;
}

/// Load the Change Map preview image when `MapScreenState.viewed` points at a
/// non-live zone/floor, decoding it off to the side of `MinimapState`.
pub(crate) fn load_viewed_map(
    mode: Res<InputMode>,
    map_state: Res<MapScreenState>,
    scene_state: Res<SceneState>,
    dat_root: Option<Res<crate::minimap::retail::MinimapDatRoot>>,
    calib: Option<ResMut<crate::minimap::retail::MapCalibration>>,
    mut viewed: ResMut<ViewedMap>,
    mut images: ResMut<Assets<Image>>,
) {
    // Change Map previews are reference maps; without that backend none load.
    let (true, Some(dat_root), Some(mut calib)) = (map_open(&mode), dat_root, calib) else {
        return;
    };
    let live_zone = scene_state.snapshot.zone_id.unwrap_or(0);
    let want = map_state.viewed_override(live_zone);
    if want == viewed.key {
        return;
    }
    let Some((zone, idx)) = want else {
        *viewed = ViewedMap::default();
        return;
    };
    let Some(root) = dat_root.0.as_ref() else {
        return;
    };
    let Some(dll) = calib.ensure_dll(root.root()) else {
        *viewed = ViewedMap::default();
        return;
    };
    // `idx` is the row's ordinal in the Change Map list, which indexes the zone's
    // maps in table order — `sub_zone_id` is not a dense index (kuluu-bqm5).
    let Some(record) = dll.zone_maps(zone).get(usize::from(idx)).copied() else {
        *viewed = ViewedMap::default();
        return;
    };
    match crate::minimap::retail::load_zone_map_image(root, &record, &mut images) {
        Some((image, aabb)) => {
            *viewed = ViewedMap {
                key: Some((zone, idx)),
                image: Some(image),
                aabb: Some(aabb),
            };
        }
        None => *viewed = ViewedMap::default(),
    }
}

pub(crate) fn update_map_screen_image(
    mode: Res<InputMode>,
    map_state: Res<MapScreenState>,
    scene_state: Res<SceneState>,
    viewed: Res<ViewedMap>,
    state: Res<MinimapState>,
    minimap_mode: Res<MinimapMode>,
    map_view: Res<MapView>,
    mut backdrop: Query<&mut BackgroundColor, With<MapScreenRoot>>,
    mut q: Query<(&mut ImageNode, &mut Node), With<MapScreenImage>>,
) {
    if !map_open(&mode) {
        return;
    }
    let (image_alpha, backdrop_alpha) = if map_state.event_view || map_state.route_chart {
        OPAQUE_MAP_ALPHAS
    } else {
        (MAP_IMAGE_ALPHA, MAP_BACKDROP_ALPHA)
    };
    if let Ok(mut background) = backdrop.single_mut() {
        background.set_if_neq(BackgroundColor(Color::BLACK.with_alpha(backdrop_alpha)));
    }
    let Ok((mut image_node, mut node)) = q.single_mut() else {
        return;
    };
    if image_node.color.alpha() != image_alpha {
        image_node.color.set_alpha(image_alpha);
    }
    let live_zone = scene_state.snapshot.zone_id.unwrap_or(0);
    let image = if map_state.viewed_override(live_zone).is_some() {
        viewed
            .image
            .clone()
            .unwrap_or(bevy::image::TRANSPARENT_IMAGE_HANDLE)
    } else {
        state.active_image(*minimap_mode)
    };
    let placement = map_view
        .full_aabb
        .zip(map_view.visible_aabb)
        .and_then(|(full, visible)| MapImagePlacement::of(full, visible))
        .unwrap_or(MapImagePlacement::FILL);
    if image_node.image != image {
        image_node.image = image;
    }
    placement.apply(&mut node);
}

/// Read-only marker inputs bundled so `update_map_screen_markers` stays under
/// Bevy's 16-parameter system limit.
#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct MarkerInputs<'w> {
    target: Res<'w, Target>,
    lock_on: Res<'w, LockOn>,
    filters: Res<'w, MarkerFilters>,
    name_colors: Res<'w, NameColorTable>,
    map_state: Res<'w, MapScreenState>,
}

#[allow(clippy::type_complexity)]
#[allow(clippy::too_many_arguments)]
pub(crate) fn update_map_screen_markers(
    mode: Res<InputMode>,
    scene_state: Res<SceneState>,
    table: Res<EntityTable>,
    map_view: Res<MapView>,
    tracking: Option<Res<crate::hud::widescan_tracking::WideScanTracking>>,
    markers: MarkerInputs,
    mut dots: ResMut<MapScreenDots>,
    mut commands: Commands,
    q_overlay_layer: Query<Entity, With<MapScreenOverlayLayer>>,
    q_self: Query<&Transform, With<IsSelf>>,
    q_transform: Query<(&Transform, &WorldEntity), Without<IsSelf>>,
    mut root_q: Query<
        &mut Node,
        (
            With<MapScreenRoot>,
            Without<MinimapDot>,
            Without<MapTrackedMarker>,
            Without<MapPlaceCursor>,
        ),
    >,
    mut q_dot: Query<
        MarkerNode,
        (
            With<MinimapDot>,
            Without<MapScreenRoot>,
            Without<MapTrackedMarker>,
            Without<MapPlaceCursor>,
        ),
    >,
    mut tracked_q: Query<
        &mut Node,
        (
            With<MapTrackedMarker>,
            Without<MinimapDot>,
            Without<MapScreenRoot>,
            Without<MapPlaceCursor>,
        ),
    >,
    mut place_q: Query<
        &mut Node,
        (
            With<MapPlaceCursor>,
            Without<MinimapDot>,
            Without<MapScreenRoot>,
            Without<MapTrackedMarker>,
        ),
    >,
    mut grid_q: Query<&mut Text, With<MapGridLabel>>,
) {
    let open = map_open(&mode);
    if let Ok(mut node) = root_q.single_mut() {
        let want = if open { Display::Flex } else { Display::None };
        if node.display != want {
            node.display = want;
        }
    }
    if !open {
        for (_, dot) in dots.by_id.drain() {
            if let Ok(mut ec) = commands.get_entity(dot) {
                ec.try_despawn();
            }
        }
        if let Ok(mut node) = tracked_q.single_mut() {
            if node.display != Display::None {
                node.display = Display::None;
            }
        }
        if let Ok(mut node) = place_q.single_mut() {
            if node.display != Display::None {
                node.display = Display::None;
            }
        }
        return;
    }

    let snap = &scene_state.snapshot;
    // Change Map preview of a foreign zone: its entities aren't ours, so drop the
    // live entity dots, tracked target, and placement crosshair (the viewed
    // zone's placed markers still render via `update_map_placed_markers`).
    if markers
        .map_state
        .viewed_override(snap.zone_id.unwrap_or(0))
        .is_some()
    {
        for (_, dot) in dots.by_id.drain() {
            if let Ok(mut ec) = commands.get_entity(dot) {
                ec.try_despawn();
            }
        }
        if let Ok(mut node) = tracked_q.single_mut() {
            if node.display != Display::None {
                node.display = Display::None;
            }
        }
        if let Ok(mut node) = place_q.single_mut() {
            if node.display != Display::None {
                node.display = Display::None;
            }
        }
        return;
    }
    let (Some(aabb), Ok(overlay_layer)) = (map_view.visible_aabb, q_overlay_layer.single()) else {
        return;
    };
    // The Map draws the player as its own bead and wedge (`MapSelfMarker`).
    let mut filters = *markers.filters;
    filters.set(overlay::MarkerCategory::SelfMarker, false);
    // Party members come from the open-time snapshot (`map_party_markers`).
    // The entity radar keeps its live dots.
    if !filters.is_visible(overlay::MarkerCategory::Pc) {
        filters.set(overlay::MarkerCategory::Party, false);
    }
    let ctx = MarkerContext::new(
        &scene_state,
        &table,
        &markers.target,
        &markers.lock_on,
        &filters,
        &markers.name_colors,
    );

    overlay::sync_marker_layer(
        aabb,
        overlay_layer,
        &ctx,
        &q_self,
        &q_transform,
        &mut dots.by_id,
        &mut commands,
        &mut q_dot,
    );

    if let (Ok(mut label), Ok(self_t), Some(full)) =
        (grid_q.single_mut(), q_self.single(), map_view.full_aabb)
    {
        let (col, row) = full.world_to_grid(self_t.translation);
        let want = format!("({col}-{row})");
        if **label != want {
            **label = want;
        }
    }

    if let Ok(mut node) = tracked_q.single_mut() {
        let tracked = tracking
            .as_deref()
            .and_then(|t| t.effective(snap.widescan.tracked));
        let uv = tracked_world(tracked, |act_index| {
            q_transform
                .iter()
                .find(|(_, we)| we.act_index == act_index)
                .map(|(tf, _)| tf.translation)
        })
        .and_then(|world| aabb.world_to_uv_or_offscreen(world));
        set_overlay_marker(&mut node, uv);
    }

    if let Ok(mut node) = place_q.single_mut() {
        let uv = (markers.map_state.mode == MapSubMode::Markers)
            .then_some(markers.map_state.map_cursor)
            .flatten();
        set_overlay_marker(&mut node, uv);
    }
}

/// Plot the server's wide-scan hits (0x0F4 entries) as dots while the Wide Scan
/// submode is up, positioned by their self-relative offsets so entries far
/// beyond the local spawn range still land on the map (kuluu-iw58). Entries
/// with a locally spawned entity are skipped: the live layer already draws them
/// with their nameplate color and facing. The list's selected row additionally
/// gets a cursor ring over its entity (kuluu-zbve).
pub(crate) fn update_map_widescan_dots(
    mode: Res<InputMode>,
    scene_state: Res<SceneState>,
    map_view: Res<MapView>,
    map_state: Res<MapScreenState>,
    mut dots: ResMut<MapWidescanDots>,
    mut commands: Commands,
    q_overlay_layer: Query<Entity, With<MapScreenOverlayLayer>>,
    q_self: Query<&Transform, With<IsSelf>>,
    q_local: Query<(&Transform, &WorldEntity), Without<IsSelf>>,
    mut q_dot: Query<&mut Node, (With<MapWidescanDot>, Without<MapWidescanCursorMarker>)>,
    mut cursor_q: Query<&mut Node, (With<MapWidescanCursorMarker>, Without<MapWidescanDot>)>,
) {
    let snap = &scene_state.snapshot;
    let live_zone = snap.zone_id.unwrap_or(0);
    let active = map_open(&mode)
        && map_state.mode == MapSubMode::WideScan
        && map_state.viewed_override(live_zone).is_none();
    let inputs = map_view
        .visible_aabb
        .zip(q_self.single().ok())
        .zip(q_overlay_layer.single().ok())
        .filter(|_| active);
    let Some(((aabb, self_t), overlay_layer)) = inputs else {
        for (_, dot) in dots.by_index.drain() {
            if let Ok(mut ec) = commands.get_entity(dot) {
                ec.try_despawn();
            }
        }
        if let Ok(mut node) = cursor_q.single_mut() {
            if node.display != Display::None {
                node.display = Display::None;
            }
        }
        return;
    };

    let selected_uv = {
        let rows = widescan_rows(snap);
        rows.get(map_state.cursor).and_then(|row| {
            let world = q_local
                .iter()
                .find(|(_, we)| we.act_index == row.act_index)
                .map(|(t, _)| t.translation)
                .or_else(|| {
                    snap.widescan
                        .entries
                        .iter()
                        .find(|e| e.act_index == row.act_index)
                        .map(|e| widescan_dot_world(self_t.translation, e.rel_x, e.rel_z))
                })?;
            aabb.world_to_uv_or_offscreen(world)
        })
    };
    if let Ok(mut node) = cursor_q.single_mut() {
        set_overlay_marker(&mut node, selected_uv);
    }

    let local: std::collections::HashSet<u16> =
        q_local.iter().map(|(_, we)| we.act_index).collect();
    let mut seen: std::collections::HashSet<u16> =
        std::collections::HashSet::with_capacity(snap.widescan.entries.len());
    let half = WIDESCAN_DOT_PX * 0.5;
    for e in &snap.widescan.entries {
        if local.contains(&e.act_index) || widescan_entry_hidden(e, snap) {
            continue;
        }
        let world = widescan_dot_world(self_t.translation, e.rel_x, e.rel_z);
        let Some(uv) = aabb.world_to_uv_or_offscreen(world) else {
            continue;
        };
        seen.insert(e.act_index);
        match dots.by_index.get(&e.act_index) {
            Some(&dot) => {
                if let Ok(mut node) = q_dot.get_mut(dot) {
                    set_overlay_marker(&mut node, Some(uv));
                }
            }
            None => {
                let dot = commands
                    .spawn((
                        InGameEntity,
                        MapWidescanDot,
                        Node {
                            position_type: PositionType::Absolute,
                            left: Val::Percent(uv.x * 100.0),
                            top: Val::Percent(uv.y * 100.0),
                            width: pt(WIDESCAN_DOT_PX),
                            height: pt(WIDESCAN_DOT_PX),
                            margin: UiRect {
                                left: pt(-half),
                                top: pt(-half),
                                ..default()
                            },
                            border_radius: BorderRadius::MAX,
                            ..default()
                        },
                        BackgroundColor(overlay::widescan_color(e.kind)),
                        ChildOf(overlay_layer),
                    ))
                    .id();
                dots.by_index.insert(e.act_index, dot);
            }
        }
    }

    let stale: Vec<u16> = dots
        .by_index
        .keys()
        .copied()
        .filter(|idx| !seen.contains(idx))
        .collect();
    for idx in stale {
        if let Some(dot) = dots.by_index.remove(&idx) {
            if let Ok(mut ec) = commands.get_entity(dot) {
                ec.try_despawn();
            }
        }
    }
}

pub(crate) fn set_overlay_marker(node: &mut Mut<Node>, uv: Option<Vec2>) {
    match uv {
        Some(uv) => {
            let (left, top) = (Val::Percent(uv.x * 100.0), Val::Percent(uv.y * 100.0));
            if node.left != left || node.top != top {
                node.left = left;
                node.top = top;
            }
            if node.display != Display::Flex {
                node.display = Display::Flex;
            }
        }
        None => {
            if node.display != Display::None {
                node.display = Display::None;
            }
        }
    }
}

/// Position the placed-marker dots (and their labels) from `MapMarkers` for the
/// displayed zone, using the same visible AABB as its map sheet.
#[allow(clippy::type_complexity)]
pub(crate) fn update_map_placed_markers(
    mode: Res<InputMode>,
    map_state: Res<MapScreenState>,
    scene_state: Res<SceneState>,
    map_markers: Res<MapMarkers>,
    map_view: Res<MapView>,
    mut dot_q: Query<(&MapPlacedMarker, &mut Node), Without<MapPlacedLabel>>,
    mut label_q: Query<(&MapPlacedLabel, &mut Text)>,
) {
    if !map_open(&mode) {
        for (_, mut node) in dot_q.iter_mut() {
            if node.display != Display::None {
                node.display = Display::None;
            }
        }
        return;
    }
    let zone = map_state
        .displayed_zone(scene_state.snapshot.zone_id)
        .unwrap_or(0);
    let aabb = map_view.visible_aabb;
    let (user, landmarks) = (map_markers.slots(zone), map_markers.landmark_slots(zone));
    let markers: Vec<Option<&MapMarker>> = user.into_iter().chain(landmarks).collect();

    for (dot, mut node) in dot_q.iter_mut() {
        let world = markers
            .get(dot.slot)
            .copied()
            .flatten()
            .and_then(|m| m.world);
        let uv = world
            .zip(aabb)
            .and_then(|(w, a)| a.world_to_uv_or_offscreen(Vec3::new(w.x, w.y, w.z)));
        set_overlay_marker(&mut node, uv);
    }
    for (label, mut text) in label_q.iter_mut() {
        let want = markers
            .get(label.slot)
            .copied()
            .flatten()
            .map(|m| m.label.as_str())
            .unwrap_or("");
        if text.as_str() != want {
            **text = want.to_string();
        }
    }
}

/// Show the Map command menu top-right: as the open command list, and beside
/// the Wide Scan list with its row marked as the open submode or the chosen
/// row's actions.
pub(super) fn update_map_side_menu(
    mode: Res<InputMode>,
    map_state: Res<MapScreenState>,
    mut root_q: Query<(&mut Node, &mut MenuList), With<MapSideMenuRoot>>,
) {
    // A route chart has no command menu.
    let shown = map_open(&mode)
        && !map_state.route_chart
        && matches!(
            map_state.mode,
            MapSubMode::Command | MapSubMode::WideScan | MapSubMode::ChangeMap
        );
    let want = shown.then(|| side_menu_list(&map_state));
    for (mut node, mut list) in &mut root_q {
        menu_list::present_with_min_width(&mut node, &mut list, want.clone(), panel_width(1.0));
    }
}

/// Pages the Wide Scan list while its scroll grip is held.
fn drag_widescan_grip(
    mode: Res<InputMode>,
    mut drag: ResMut<crate::hud::list_view::ScrollGripDrag>,
    thumbs: Query<Entity, With<MapScrollThumb>>,
    scene_state: Res<SceneState>,
    mut map_state: ResMut<MapScreenState>,
) {
    let Ok(thumb) = thumbs.single() else {
        return;
    };
    if !map_open(&mode)
        || map_state.mode != MapSubMode::WideScan
        || map_state.widescan_action.is_some()
    {
        return;
    }
    let total = widescan_rows(&scene_state.snapshot).len();
    let (start, cursor) = (map_state.list_view.start, map_state.cursor);
    if let Some((start, cursor)) = drag.page_for(thumb, start, cursor, total, WIDESCAN_VISIBLE_ROWS)
    {
        map_state.list_view.start = start;
        map_state.cursor = cursor;
    }
}

/// Scrolls the Wide Scan list to its cursor and draws its scroll bar, which a
/// list of one page does not have.
fn update_widescan_scrollbar(
    mode: Res<InputMode>,
    scene_state: Res<SceneState>,
    mut map_state: ResMut<MapScreenState>,
    mut tracks: Query<&mut Node, (With<MapScrollTrack>, Without<MapScrollThumb>)>,
    mut thumbs: Query<&mut Node, (With<MapScrollThumb>, Without<MapScrollTrack>)>,
) {
    let listed = map_open(&mode) && map_state.mode == MapSubMode::WideScan;
    let total = if listed {
        let total = widescan_rows(&scene_state.snapshot).len();
        let mut view = map_state.list_view;
        view.follow(map_state.cursor, total);
        if view != map_state.list_view {
            map_state.list_view = view;
        }
        total
    } else {
        0
    };
    if let (Ok(mut track), Ok(mut thumb)) = (tracks.single_mut(), thumbs.single_mut()) {
        crate::hud::list_view::apply_scrollbar_page(
            &mut track,
            &mut thumb,
            map_state.list_view.start,
            total,
            WIDESCAN_VISIBLE_ROWS,
        );
    }
}

/// The list panel's rows for the scroll window starting at `start`, with the
/// cursor row relative to the window. A Wide Scan row that opened its actions
/// keeps the cursor mark, but the side menu holds the pointer.
fn panel_list(state: &MapScreenState, rows: &[PanelRow], start: usize, visible: usize) -> MenuList {
    let window = rows.iter().skip(start).take(visible);
    MenuList {
        rows: window
            .clone()
            .map(|entry| MenuListRow {
                note: (!entry.detail.is_empty()).then(|| entry.detail.clone()),
                // The reference keeps marker slot names white on the cursor
                // slot; only its pill takes the focus colour.
                label_tint: (entry.slot_icon.is_some()
                    || (!entry.is_cursor && entry.color != theme::TEXT))
                    .then_some(entry.color),
                slot_pill: entry.slot_icon,
                pill: entry.party,
                square_icon: entry.party,
                ..MenuListRow::new(&entry.text)
            })
            .collect(),
        cursor: window.clone().position(|entry| entry.is_cursor),
        focused: state.widescan_action.is_none() && !marker_step_open(state),
        ..default()
    }
}

/// A Markers step past the slot list holds input: the slot menu, placement
/// or naming. The reference hides the list pointer during each.
fn marker_step_open(state: &MapScreenState) -> bool {
    state.mode == MapSubMode::Markers
        && (state.marker_menu_open || state.map_cursor.is_some() || state.marker_entry.is_some())
}

pub(super) fn update_map_panel(
    mode: Res<InputMode>,
    map_state: Res<MapScreenState>,
    scene_state: Res<SceneState>,
    map_markers: Res<MapMarkers>,
    catalog: Res<ChangeMapCatalog>,
    party: Res<crate::hud::map_party_markers::MapPartySnapshot>,
    mut panel_root_q: Query<(&mut Node, &mut HudPlace, &mut MenuList), With<MapPanelRoot>>,
    mut title_q: Query<&mut Text, (With<MapPanelTitle>, Without<MapGridLabel>)>,
    mut grid_anchor_q: Query<&mut Node, (With<MapGridAnchor>, Without<MapPanelRoot>)>,
) {
    let open = map_open(&mode);
    // The command menu is the side menu's list, not this panel's.
    let shown = open && map_state.mode != MapSubMode::Command;
    let snap = &scene_state.snapshot;
    let want = shown.then(|| {
        let zone = map_state.displayed_zone(snap.zone_id).unwrap_or(0);
        let slots = map_markers.listed(zone, map_state.event_view);
        let rows = panel_rows(&map_state, snap, &slots, &catalog, &party.pins);
        let visible = visible_rows(map_state.mode);
        let start = if map_state.mode == MapSubMode::WideScan {
            map_state.list_view.start
        } else {
            panel_scroll_start(map_state.cursor, visible)
        };
        panel_list(&map_state, &rows, start, visible)
    });
    if let Ok((mut node, mut place, mut list)) = panel_root_q.single_mut() {
        let region = panel_region(map_state.mode);
        if place.region != region {
            place.region = region;
        }
        // The lists are content-sized: the ten marker slots never scroll and
        // the others show a fixed window.
        if node.height != Val::Auto {
            node.height = Val::Auto;
        }
        let width = panel_width(if map_state.mode == MapSubMode::ChangeMap {
            CHANGE_MAP_WIDTH_SCALE
        } else {
            1.0
        });
        if node.width != width {
            node.width = width;
        }
        // The scrolling lists clip their rows. The Markers list never
        // scrolls, and its slot menu and page arrows stand outside it.
        let overflow = if map_state.mode == MapSubMode::Markers {
            Overflow::visible()
        } else {
            Overflow::clip_y()
        };
        if node.overflow != overflow {
            node.overflow = overflow;
        }
        menu_list::present_with_min_width(&mut node, &mut list, want, width);
    }
    // The grid label stands to the right of the Wide Scan list, not over it.
    let label_room = if shown && map_state.mode == MapSubMode::WideScan {
        panel_width(1.0)
    } else {
        Val::ZERO
    };
    for mut node in &mut grid_anchor_q {
        if node.padding.left != label_room {
            node.padding.left = label_room;
        }
    }
    if !open {
        return;
    }
    // The help bar names the Wide Scan list, so its frame carries no title.
    let submode_name = if map_state.mode == MapSubMode::WideScan {
        ""
    } else {
        map_state.mode.title()
    };
    if let Ok(mut t) = title_q.single_mut() {
        if **t != *submode_name {
            **t = submode_name.to_string();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn origin() -> kuluu_snapshot::Vec3 {
        kuluu_snapshot::Vec3 {
            x: 0.0,
            y: 0.0,
            z: 0.0,
        }
    }

    fn marker_rows(state: &MapScreenState, markers: Vec<MapMarker>) -> Vec<PanelRow> {
        let mut by_zone = MapMarkers::default();
        by_zone.by_zone.insert(0, markers);
        panel_rows(
            state,
            &SceneSnapshot::default(),
            &by_zone.slots(0),
            &ChangeMapCatalog::default(),
            &[],
        )
    }

    #[test]
    fn the_markers_list_shows_ten_slots_with_the_first_selected() {
        let state = MapScreenState {
            mode: MapSubMode::Markers,
            ..Default::default()
        };
        let plain = MARKER_PAGE_ICONS[0];
        let lit = plain.mix(&Color::WHITE, MARKER_LIT_MIX);
        let arva = MapMarker::at(origin(), "Arva");
        for (markers, first, icon) in [(vec![], "", plain), (vec![arva], "Arva", lit)] {
            let rows = marker_rows(&state, markers);
            assert_eq!(rows.len(), 10);
            assert_eq!(rows[0].text, first);
            assert_eq!(rows[0].slot_icon, Some(icon));
            assert!(rows[0].is_cursor);
            assert!(rows[1..]
                .iter()
                .all(|row| row.text.is_empty() && !row.is_cursor));
            assert!(rows[1..].iter().all(|row| row.slot_icon == Some(plain)));
        }
    }

    #[test]
    fn the_second_marker_page_shows_slots_eleven_to_twenty_with_its_icon() {
        let markers = (0..12)
            .map(|i| MapMarker::at(origin(), format!("M{i}")))
            .collect();
        let state = MapScreenState {
            mode: MapSubMode::Markers,
            cursor: 1,
            marker_page: 1,
            ..Default::default()
        };
        let rows = marker_rows(&state, markers);
        assert_eq!(rows.len(), MARKER_SLOT_ROWS);
        assert_eq!(rows[0].text, "M10");
        assert_eq!(rows[1].text, "M11");
        assert!(rows[1].is_cursor);
        assert!(rows[2..].iter().all(|row| row.text.is_empty()));
        let plain = MARKER_PAGE_ICONS[1];
        let lit = plain.mix(&Color::WHITE, MARKER_LIT_MIX);
        assert!(rows[..2].iter().all(|row| row.slot_icon == Some(lit)));
        assert!(rows[2..].iter().all(|row| row.slot_icon == Some(plain)));
        let list = panel_list(&state, &rows, 0, MARKER_SLOT_ROWS);
        assert_eq!(list.rows[5].slot_pill, Some(plain));
        assert_eq!(
            list.rows[1].label_tint,
            Some(theme::TEXT),
            "the cursor slot name stays white"
        );
    }

    #[test]
    fn a_named_slot_without_a_marker_keeps_its_name_and_a_dim_icon() {
        let state = MapScreenState {
            mode: MapSubMode::Markers,
            cursor: 2,
            ..Default::default()
        };
        let named = MapMarker {
            world: None,
            label: "Ab".into(),
            slot: Some(2),
        };
        let rows = marker_rows(&state, vec![named]);
        assert_eq!(rows[2].text, "Ab");
        assert_eq!(rows[2].slot_icon, Some(MARKER_PAGE_ICONS[0]));
        assert!(rows[..2].iter().all(|row| row.text.is_empty()));
    }

    #[test]
    fn the_name_being_typed_shows_in_the_cursor_slot_and_the_pointer_hides() {
        let mut state = MapScreenState {
            mode: MapSubMode::Markers,
            cursor: 3,
            marker_entry: Some("Cam".into()),
            ..Default::default()
        };
        let rows = marker_rows(&state, vec![]);
        assert_eq!(rows[3].text, "Cam|");
        assert_eq!(rows[3].slot_icon, Some(MARKER_PAGE_ICONS[0]));
        assert!(!panel_list(&state, &rows, 0, MARKER_SLOT_ROWS).focused);
        // Naming after placement lights the icon at once.
        state.map_cursor = Some(Vec2::splat(0.5));
        let rows = marker_rows(&state, vec![]);
        assert_eq!(
            rows[3].slot_icon,
            Some(MARKER_PAGE_ICONS[0].mix(&Color::WHITE, MARKER_LIT_MIX))
        );
        assert_eq!(state.help_title(), Some("Markers"));
        state.marker_entry = None;
        assert_eq!(state.help_title(), Some(""), "placement blanks the title");
    }

    #[test]
    fn the_map_menu_and_the_markers_list_take_the_shared_panel_width() {
        assert_eq!(panel_width(1.0), style::space::PANEL_WIDTH.val());
        let state = MapScreenState::default();
        assert!(side_menu_list(&state).rows.iter().all(|row| row.pill));
    }

    #[test]
    fn the_map_title_names_the_previewed_zone_before_the_live_zone() {
        let resolver = ZoneNameResolver::new(|zone| match zone {
            234 => Some("Bastok_Mines"),
            235 => Some("Bastok_Markets"),
            _ => None,
        });
        let mut state = MapScreenState::default();
        assert_eq!(
            state.viewed_zone_name(Some(234), &resolver).as_deref(),
            Some("Bastok Mines")
        );
        state.viewed = Some((235, 0));
        assert_eq!(
            state.viewed_zone_name(Some(234), &resolver).as_deref(),
            Some("Bastok Markets")
        );
        assert_eq!(
            MapScreenState::default().viewed_zone_name(None, &resolver),
            None
        );
    }
    use kuluu_snapshot::{Entity, EntityKind, Vec3, WidescanEntry, WidescanList};

    fn entry(act_index: u16, level: u8, kind: u8, rel_x: i16, rel_z: i16) -> WidescanEntry {
        WidescanEntry {
            act_index,
            level,
            kind,
            rel_x,
            rel_z,
            name: String::new(),
        }
    }

    fn named_entry(act_index: u16, level: u8, kind: u8, rel_x: i16, rel_z: i16) -> WidescanEntry {
        WidescanEntry {
            name: format!("E{act_index}"),
            ..entry(act_index, level, kind, rel_x, rel_z)
        }
    }

    #[test]
    fn widescan_rows_list_creatures_first_in_reply_order() {
        let snap = SceneSnapshot {
            widescan: WidescanList {
                entries: vec![
                    named_entry(3, 9, 1, 6, 8),   // NPC
                    named_entry(1, 5, 2, 30, 40), // dist 50
                    named_entry(4, 0, 1, 1, 1),   // NPC
                    named_entry(2, 3, 2, 3, 4),   // dist 5
                ],
                tracked: None,
            },
            ..Default::default()
        };
        let rows = widescan_rows(&snap);
        let order: Vec<u16> = rows.iter().map(|r| r.act_index).collect();
        assert_eq!(
            order,
            vec![1, 2, 3, 4],
            "creatures lead; distance does not reorder a group"
        );
    }

    #[test]
    fn widescan_npc_and_mob_rows_are_white() {
        let snap = SceneSnapshot {
            widescan: WidescanList {
                entries: vec![named_entry(1, 0, 1, 1, 1), named_entry(2, 5, 2, 1, 1)],
                tracked: None,
            },
            ..Default::default()
        };
        let rows = widescan_rows(&snap);
        assert_eq!(rows[0].color, theme::TEXT);
        assert_eq!(rows[1].color, theme::TEXT);
    }

    #[test]
    fn widescan_unnamed_entries_get_generic_kind_labels() {
        // No name and no local entity (beyond spawn range): npc/mob entries
        // must still be listed and trackable (kuluu-iw58), while an unnamed
        // CHAR entry is hidden like the reference (unverified lead) (XiPackets 0x00F4 Type note).
        let snap = SceneSnapshot {
            widescan: WidescanList {
                entries: vec![
                    entry(48, 24, 2, 1, 1),
                    entry(190, 0, 1, 2, 2),
                    entry(300, 0, 0, 3, 3),
                ],
                tracked: None,
            },
            ..Default::default()
        };
        let rows = widescan_rows(&snap);
        let labels: Vec<&str> = rows.iter().map(|r| r.label.as_str()).collect();
        assert_eq!(labels, vec!["Mob", "NPC"], "unnamed CHAR is hidden");
        assert_eq!(rows[0].act_index, 48, "generic rows keep their act_index");
    }

    #[test]
    fn widescan_named_entry_keeps_server_name() {
        // The session enriches empty sName from the zone NPC-name DAT before
        // the entry reaches the snapshot; a named entry must never fall back
        // to the generic kind label.
        let snap = SceneSnapshot {
            widescan: WidescanList {
                entries: vec![named_entry(9, 12, 2, 1, 1)],
                tracked: None,
            },
            ..Default::default()
        };
        assert_eq!(widescan_rows(&snap)[0].label, "E9");
    }

    #[test]
    fn panel_scroll_keeps_the_cursor_at_or_above_the_window_middle() {
        // A cursor at the very end of a long list must stay at visual row
        // PANEL_ROWS/2, never drift toward the clipped bottom (kuluu-pfpt).
        let last = 40;
        assert_eq!(last - panel_scroll_start(last, PANEL_ROWS), PANEL_ROWS / 2);
        assert_eq!(
            panel_scroll_start(3, PANEL_ROWS),
            0,
            "short lists start at the top"
        );
        let visible = visible_rows(MapSubMode::WideScan);
        assert_eq!(visible, 10);
        assert_eq!(last - panel_scroll_start(last, visible), visible / 2);
    }

    #[test]
    fn widescan_dot_world_maps_rel_offsets_onto_the_map_plane() {
        // rel_x/rel_z are LSB's horizontal deltas; wire y = lsb_z, so Bevy
        // X += rel_x and Z -= rel_z while height is untouched (scene::ffxi_to_bevy).
        let world = widescan_dot_world(bevy::math::Vec3::new(10.0, 5.0, -20.0), 3, 4);
        assert_eq!(world, bevy::math::Vec3::new(13.0, 5.0, -24.0));
    }

    #[test]
    fn widescan_row_name_falls_back_to_local_entity() {
        let mut snap = SceneSnapshot {
            widescan: WidescanList {
                entries: vec![entry(7, 12, 2, 1, 1)],
                tracked: None,
            },
            ..Default::default()
        };
        snap.entities.push(Entity {
            id: 0x400_0007,
            act_index: 7,
            kind: EntityKind::Mob,
            name: Some("Orcish Fodder".to_string()),
            pos: Vec3::default(),
            heading: 0,
            hp_pct: None,
            bt_target_id: 0,
            name_vis: None,
            face_target: 0,
            position_update: None,
            claim_id: 0,
            speed: 0,
            speed_base: 0,
            look: None,
            animation: 0,
            animationsub: 0,
            mount: None,
            status: 0,
            char_flags: Default::default(),
            monstrosity: false,
        });
        let rows = widescan_rows(&snap);
        assert_eq!(rows[0].label, "Orcish Fodder");
    }

    fn test_entity(id: u32, act_index: u16) -> Entity {
        Entity {
            id,
            act_index,
            kind: EntityKind::Npc,
            name: None,
            pos: Vec3::default(),
            heading: 0,
            hp_pct: None,
            bt_target_id: 0,
            name_vis: None,
            face_target: 0,
            position_update: None,
            claim_id: 0,
            speed: 0,
            speed_base: 0,
            look: None,
            animation: 0,
            animationsub: 0,
            mount: None,
            status: 0,
            char_flags: Default::default(),
            monstrosity: false,
        }
    }

    #[test]
    fn widescan_entry_focus_prefers_the_spawned_entity_then_the_offset() {
        let mut snap = SceneSnapshot {
            widescan: WidescanList {
                entries: vec![entry(7, 0, 1, 3, 4), entry(9, 0, 1, 3, 4)],
                tracked: None,
            },
            self_char_id: Some(1),
            ..Default::default()
        };
        let mut me = test_entity(1, 1);
        me.pos = Vec3 {
            x: 10.0,
            y: 20.0,
            z: 0.0,
        };
        let mut npc = test_entity(0x100_0007, 7);
        npc.pos = Vec3 {
            x: -5.0,
            y: 6.0,
            z: 0.0,
        };
        snap.entities.extend([me, npc]);
        let spawned = kuluu_render_core::coords::ffxi_to_bevy(Vec3 {
            x: -5.0,
            y: 6.0,
            z: 0.0,
        });
        assert_eq!(
            widescan_entry_focus(&snap, 7),
            Some(bevy::math::Vec2::new(spawned.x, spawned.z))
        );
        let me_world = kuluu_render_core::coords::ffxi_to_bevy(Vec3 {
            x: 10.0,
            y: 20.0,
            z: 0.0,
        });
        let offset = widescan_dot_world(me_world, 3, 4);
        assert_eq!(
            widescan_entry_focus(&snap, 9),
            Some(bevy::math::Vec2::new(offset.x, offset.z))
        );
        assert_eq!(widescan_entry_focus(&snap, 11), None);
    }

    /// Gated on an identified retail-2026 install (self-skips). Every floor the Change Map list
    /// offers must resolve the way `load_viewed_map` resolves it, by indexing
    /// the zone's DLL records, or it previews blank. A player holding every map
    /// key item sees every region the install lists.
    #[test]
    fn every_change_map_floor_resolves_to_a_dll_record_on_a_retail_install() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let Ok(dll) = ffxi_dat::main_dll::MainDll::load(root.root()) else {
            return;
        };
        let catalog = ChangeMapCatalog::from_dll(&dll).with_names(&root);
        assert!(!catalog.is_empty(), "the retail DLL names zones with maps");
        // POLUtils lists a third Windurst Waters map the DLL table dropped.
        assert_eq!(catalog.map_count(238), 2);
        assert_eq!(catalog.map_count(50), 2);
        assert_eq!(catalog.map_count(157), 6);
        assert_eq!(catalog.map_count(77), 0);

        let owned: Vec<u16> = (0..0x1000).collect();
        let regions = change_map_rows(ChangeMapPage::Regions, &catalog, &owned);
        assert_eq!(regions[0].label, "Current Area");
        assert_eq!(regions[1].label, "San d'Oria");
        assert_eq!(regions[1].detail, "[4]");
        for region in &regions {
            let ChangeMapChoice::Region(index) = region.choice else {
                continue;
            };
            for area in change_map_rows(ChangeMapPage::Areas(index), &catalog, &owned) {
                let ChangeMapChoice::Area(zone) = area.choice else {
                    panic!("an area row names a zone");
                };
                for floor in change_map_rows(ChangeMapPage::Floors(zone), &catalog, &owned) {
                    let ChangeMapChoice::Floor(zone, idx) = floor.choice else {
                        panic!("a floor row names a map");
                    };
                    assert!(
                        dll.zone_maps(zone).get(usize::from(idx)).is_some(),
                        "{} floor {idx} has no DLL record to preview",
                        region.label
                    );
                }
            }
        }
    }

    #[test]
    fn command_submode_lists_three_rows_with_cursor() {
        let state = MapScreenState {
            cursor: 1,
            ..Default::default()
        };
        let snap = SceneSnapshot::default();
        let rows = panel_rows(&state, &snap, &[], &ChangeMapCatalog::default(), &[]);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].text, "Markers");
        assert!(rows[1].is_cursor, "cursor on Wide Scan");
        assert!(!rows[0].is_cursor);
    }

    #[test]
    fn zoom_starts_at_the_default_and_stops_at_both_limits() {
        let mut zoom = MapZoom::default();
        assert_eq!(zoom.get(), MapZoom::DEFAULT);
        zoom.hold(1.0, 0.25);
        assert!((zoom.get() - 2.3).abs() < 1e-5);
        zoom.hold(1.0, 10.0);
        assert_eq!(zoom.get(), MapZoom::MAX);
        zoom.hold(-1.0, 10.0);
        assert_eq!(zoom.get(), MapZoom::MIN);
    }

    #[test]
    fn the_open_reset_leaves_an_event_map_as_the_event_set_it() {
        use bevy::ecs::system::RunSystemOnce;
        let mut world = World::new();
        let mut stack = kuluu_render_ui::input_mode::MenuStack::root();
        stack.push(MenuKind::Map);
        world.insert_resource(InputMode::Menu(stack));
        world.insert_resource(MapScreenState {
            mode: MapSubMode::Markers,
            focus: Some(Vec2::new(3.0, 4.0)),
            event_view: true,
            ..Default::default()
        });
        world.run_system_once(reset_map_screen_on_open).unwrap();
        let state = world.resource::<MapScreenState>();
        assert_eq!(state.mode, MapSubMode::Markers);
        assert_eq!(state.focus, Some(Vec2::new(3.0, 4.0)));

        world.resource_mut::<MapScreenState>().event_view = false;
        world.insert_resource(InputMode::World);
        world.run_system_once(reset_map_screen_on_open).unwrap();
        let mut stack = kuluu_render_ui::input_mode::MenuStack::root();
        stack.push(MenuKind::Map);
        world.insert_resource(InputMode::Menu(stack));
        world.run_system_once(reset_map_screen_on_open).unwrap();
        assert_eq!(world.resource::<MapScreenState>().mode, MapSubMode::Command);
    }

    #[test]
    fn closing_the_map_keeps_its_zoom() {
        let mut s = MapScreenState::default();
        s.zoom.hold(1.0, 0.5);
        s.focus = Some(Vec2::ONE);
        s.mode = MapSubMode::Markers;
        let zoom = s.zoom;
        s.reset();
        assert_eq!(s.zoom, zoom);
        assert_eq!(s.focus, None);
        assert_eq!(s.mode, MapSubMode::Command);
    }

    fn square_map() -> crate::minimap::MinimapAabb {
        crate::minimap::MinimapAabb {
            min: Vec2::new(-256.0, -256.0),
            max: Vec2::new(256.0, 256.0),
        }
    }

    // reference-v23-map at 1280x720: 2.5, 5.0 and 10.0 px per map texel at
    // zoom 1, 2 and 4, with the player dot at column 505 and the centre row.
    #[test]
    fn the_focus_draws_at_the_anchor_with_one_scale_on_both_axes() {
        let focus = Vec2::new(20.0, -30.0);
        let window = map_visible_window(square_map(), focus, 2.0, 720.0 / 1280.0);
        let shown = window.max - window.min;
        assert_eq!(shown, Vec2::new(256.0, 144.0));
        assert!(((focus - window.min) / shown - MAP_FOCUS_ANCHOR).length() < 1e-5);
    }

    // reference-v23-map 86-out-max: at zoom 1 the image spans the window width
    // and the player dot leaves the anchor column.
    #[test]
    fn the_window_stops_at_the_image_edge() {
        let full = square_map();
        let wide = map_visible_window(full, Vec2::new(20.0, -30.0), 1.0, 0.5625);
        assert_eq!((wide.min.x, wide.max.x), (full.min.x, full.max.x));
        let corner = map_visible_window(full, Vec2::new(250.0, 250.0), 2.0, 0.5625);
        assert_eq!(corner.max, full.max);
    }

    // reference trial rvly.1: 15 px per frame at 1280 wide, in all four
    // directions, whatever the zoom.
    #[test]
    fn a_pan_key_moves_the_map_fifteen_pixels_per_frame_at_any_zoom() {
        for zoom in [1.0_f32, 2.0, 4.0] {
            let window = map_visible_window(square_map(), Vec2::ZERO, zoom, 0.5625);
            let width = window.max.x - window.min.x;
            let offset = map_pan_offset(Vec2::new(0.0, 1.0), 6.0 / 30.0, width);
            let pixels = -offset.y / width * 1280.0;
            assert!((pixels - 90.0).abs() < 1e-3, "zoom {zoom}: {pixels}");
        }
        let right = map_pan_offset(Vec2::new(1.0, 0.0), 1.0 / 30.0, 256.0);
        let left = map_pan_offset(Vec2::new(-1.0, 0.0), 1.0 / 30.0, 256.0);
        assert!(right.x > 0.0 && right.y == 0.0 && left == -right);
        assert_eq!(map_pan_offset(Vec2::ZERO, 1.0, 256.0), Vec2::ZERO);
    }

    // reference trial rvly.1: a pan against the image edge stops there and a
    // pan back moves at once; the window keeps no overshoot.
    #[test]
    fn a_pan_into_the_edge_clamps_and_leaves_no_overshoot() {
        let full = square_map();
        let mut focus = Vec2::new(0.0, 200.0);
        for _ in 0..200 {
            let window = map_visible_window(full, focus, 2.0, 0.5625);
            let held = window.min + MAP_FOCUS_ANCHOR * (window.max - window.min);
            let width = window.max.x - window.min.x;
            focus = held + map_pan_offset(Vec2::new(0.0, -1.0), 1.0 / 30.0, width);
        }
        let stopped = map_visible_window(full, focus, 2.0, 0.5625);
        assert_eq!(stopped.max.y, full.max.y);
        let held = stopped.min + MAP_FOCUS_ANCHOR * (stopped.max - stopped.min);
        let width = stopped.max.x - stopped.min.x;
        let back = map_visible_window(
            full,
            held + map_pan_offset(Vec2::new(0.0, 1.0), 2.0 / 30.0, width),
            2.0,
            0.5625,
        );
        let moved_px = (stopped.min.y - back.min.y) / width * 1280.0;
        assert!((moved_px - 30.0).abs() < 1e-3, "{moved_px}");
    }

    /// Headless draw-level proof for event 503 (Southern San d'Oria new-character
    /// CS): the MAPSCHEDULOR beat opens the full-screen Map with Ailevia's marker
    /// while HIDE_HUD is live — assert the map roots actually flip visible and the
    /// placed-marker dot lands at the recorded position: a drawn map, not just an
    /// emitted event (recorded beat: map_open{map_id 230} + marker "Ailevia" @
    /// x_milli -10264 / y_milli -363).
    mod event503_draw {
        use super::*;
        use crate::minimap::MinimapAabb;
        /// The outer tests module globs in kuluu_snapshot::{Entity, Vec3}; these
        /// explicit imports shadow those for Bevy's query types.
        use bevy::ecs::entity::Entity;
        use bevy::ecs::system::RunSystemOnce;
        use kuluu_render_ui::input_mode::MenuStack;

        /// The recorded Ailevia marker in Bevy world meters: wire x_milli -10264 /
        /// y_milli -363 is (x, z) after the ffxi_to_bevy axis swap.
        const AILEVIA_X: f32 = -10.264;
        const AILEVIA_Z: f32 = -0.363;

        /// The test's visible window: a 100×100 m square centred on the origin,
        /// containing the recorded marker.
        fn test_aabb() -> MinimapAabb {
            MinimapAabb {
                min: Vec2::new(-50.0, -50.0),
                max: Vec2::new(50.0, 50.0),
            }
        }

        fn map_mode() -> InputMode {
            let mut stack = MenuStack::root();
            stack.push(MenuKind::Map);
            InputMode::Menu(stack)
        }

        /// Bare world with the map tree spawned hidden, as `add_hud_spawners` leaves it.
        fn app_with_map() -> App {
            let mut app = App::new();
            app.init_resource::<Assets<Image>>()
                .init_resource::<SceneState>()
                .insert_resource(InputMode::default())
                .init_resource::<EntityTable>()
                .init_resource::<Target>()
                .init_resource::<LockOn>()
                .init_resource::<MarkerFilters>()
                .init_resource::<NameColorTable>()
                .init_resource::<MapScreenState>()
                .init_resource::<MapView>()
                .init_resource::<ViewedMap>()
                .init_resource::<MapScreenDots>()
                .init_resource::<MapMarkers>()
                .init_resource::<crate::hud::map_party_markers::MapPartySnapshot>()
                .init_resource::<ChangeMapCatalog>();
            app.world_mut().run_system_once(spawn_map_screen).unwrap();
            app
        }

        /// The systems that own the map's visible state; in the live app they run
        /// after `event_map_sync_system` has pushed MenuKind::Map.
        fn run_draw(app: &mut App) {
            app.world_mut()
                .run_system_once(update_map_screen_markers)
                .unwrap();
            app.world_mut()
                .run_system_once(update_map_placed_markers)
                .unwrap();
            app.world_mut().run_system_once(update_map_panel).unwrap();
            app.world_mut()
                .run_system_once(update_map_side_menu)
                .unwrap();
        }

        #[test]
        fn the_map_runs_on_map_data_alone() {
            let mut app = app_with_map();
            app.add_plugins(crate::minimap::MapDataPlugin);
            *app.world_mut().resource_mut::<InputMode>() = map_mode();
            app.world_mut().run_system_once(update_map_view).unwrap();
            app.world_mut().run_system_once(load_viewed_map).unwrap();
            app.world_mut()
                .run_system_once(refresh_change_map_catalog)
                .unwrap();
            run_draw(&mut app);
            assert!(!app
                .world()
                .contains_resource::<crate::minimap::MinimapView>());
            assert!(app.world().resource::<ChangeMapCatalog>().is_empty());
        }

        #[test]
        fn the_player_bead_sits_at_the_map_position_and_hides_with_the_map() {
            let mut app = app_with_map();
            app.world_mut()
                .spawn((IsSelf, Transform::from_xyz(-10.0, 0.0, 25.0)));
            app.world_mut().insert_resource(map_mode());
            app.world_mut().resource_mut::<MapView>().visible_aabb = Some(test_aabb());
            let run = |app: &mut App| {
                app.world_mut()
                    .run_system_once(update_map_self_marker)
                    .unwrap()
            };
            run(&mut app);
            let node = app
                .world_mut()
                .query_filtered::<&Node, With<MapSelfMarker>>()
                .single(app.world())
                .unwrap()
                .clone();
            assert_eq!(node.display, Display::Flex);
            assert!((val_percent(&node.left).unwrap() - 40.0).abs() < 1e-3);
            assert!((val_percent(&node.top).unwrap() - 75.0).abs() < 1e-3);

            *app.world_mut().resource_mut::<InputMode>() = InputMode::World;
            run(&mut app);
            let node = app
                .world_mut()
                .query_filtered::<&Node, With<MapSelfMarker>>()
                .single(app.world())
                .unwrap();
            assert_eq!(node.display, Display::None);
        }

        #[test]
        fn the_wedge_turns_to_the_player_facing() {
            let mut app = app_with_map();
            // Heading 0 faces world +X, east on the map; a quarter turn faces
            // +Z, south (reference rot 0 and rot 64).
            let self_id = app
                .world_mut()
                .spawn((
                    IsSelf,
                    Transform::from_rotation(kuluu_render_core::coords::heading_to_quat(0)),
                ))
                .id();
            app.world_mut().insert_resource(map_mode());
            app.world_mut().insert_resource(Time::<()>::default());
            let angle = |app: &mut App| {
                app.world_mut()
                    .run_system_once(animate_map_self_marker)
                    .unwrap();
                app.world_mut()
                    .query_filtered::<&UiTransform, With<MapSelfFacing>>()
                    .single(app.world())
                    .unwrap()
                    .rotation
                    .as_radians()
            };
            assert!(angle(&mut app).abs() < 1e-4);
            app.world_mut()
                .entity_mut(self_id)
                .insert(Transform::from_rotation(
                    kuluu_render_core::coords::heading_to_quat(64),
                ));
            let down = angle(&mut app);
            assert!(
                (down - std::f32::consts::FRAC_PI_2).abs() < 1e-4,
                "a quarter turn points the wedge down the screen, got {down}"
            );
        }

        fn stamp_display(world: &mut World) -> Display {
            world
                .query_filtered::<&Node, With<MapNoMapStamp>>()
                .single(world)
                .unwrap()
                .display
        }

        #[test]
        fn the_no_map_parchment_shows_only_without_the_key_item() {
            use crate::minimap::retail::MapOwnership;
            let mut app = app_with_map();
            app.insert_resource(MapOwnership {
                key_item: Some(402),
                no_map: true,
            });
            app.world_mut()
                .run_system_once(update_map_no_map_stamp)
                .unwrap();
            assert_eq!(stamp_display(app.world_mut()), Display::None, "map closed");
            *app.world_mut().resource_mut::<InputMode>() = map_mode();
            app.world_mut()
                .run_system_once(update_map_no_map_stamp)
                .unwrap();
            assert_eq!(stamp_display(app.world_mut()), Display::Flex);
            // The list panel is a separate root, so it stays reachable.
            app.world_mut().resource_mut::<MapScreenState>().mode = MapSubMode::Markers;
            app.world_mut().run_system_once(update_map_panel).unwrap();
            assert_ne!(panel_display(app.world_mut()), Display::None);
            *app.world_mut().resource_mut::<MapOwnership>() = MapOwnership {
                key_item: Some(402),
                no_map: false,
            };
            app.world_mut()
                .run_system_once(update_map_no_map_stamp)
                .unwrap();
            assert_eq!(stamp_display(app.world_mut()), Display::None);
        }

        fn root_display(world: &mut World) -> Display {
            world
                .query_filtered::<&Node, With<MapScreenRoot>>()
                .iter(world)
                .next()
                .expect("map root spawned")
                .display
        }

        fn panel_display(world: &mut World) -> Display {
            world
                .query_filtered::<&Node, With<MapPanelRoot>>()
                .iter(world)
                .next()
                .expect("panel root spawned")
                .display
        }

        fn side_menu_display(world: &mut World) -> Display {
            world
                .query_filtered::<&Node, With<MapSideMenuRoot>>()
                .single(world)
                .expect("side menu spawned")
                .display
        }

        /// The shown side menu rows as (text, highlighted), in slot order.
        fn side_menu_text(world: &mut World) -> Vec<(String, bool)> {
            let list = world
                .query_filtered::<&MenuList, With<MapSideMenuRoot>>()
                .single(world)
                .expect("side menu spawned")
                .clone();
            list.rows
                .iter()
                .enumerate()
                .map(|(i, row)| (row.label.clone(), list.cursor == Some(i)))
                .collect()
        }

        fn scroll_bar(app: &mut App, entries: u16, cursor: usize) -> (Display, Val) {
            app.world_mut()
                .resource_mut::<SceneState>()
                .snapshot
                .widescan
                .entries = (1..=entries).map(|i| named_entry(i, 1, 2, 1, 1)).collect();
            app.world_mut().resource_mut::<MapScreenState>().cursor = cursor;
            app.world_mut()
                .run_system_once(update_widescan_scrollbar)
                .unwrap();
            let world = app.world_mut();
            let display = world
                .query_filtered::<&Node, With<MapScrollTrack>>()
                .single(world)
                .expect("track spawned")
                .display;
            let top = world
                .query_filtered::<&Node, With<MapScrollThumb>>()
                .single(world)
                .expect("thumb spawned")
                .top;
            (display, top)
        }

        #[test]
        fn a_wide_scan_list_of_more_than_one_page_has_a_scroll_bar() {
            let mut app = app_with_map();
            *app.world_mut().resource_mut::<InputMode>() = map_mode();
            app.world_mut().resource_mut::<MapScreenState>().mode = MapSubMode::WideScan;

            assert_eq!(scroll_bar(&mut app, 10, 9).0, Display::None);
            assert_eq!(
                scroll_bar(&mut app, 20, 9),
                (Display::Flex, Val::Percent(0.0))
            );
            // The list scrolls only past the last drawn row, and the grip
            // follows its first row.
            assert_eq!(scroll_bar(&mut app, 20, 14).1, Val::Percent(25.0));
            assert_eq!(scroll_bar(&mut app, 20, 6).1, Val::Percent(25.0));
            assert_eq!(scroll_bar(&mut app, 20, 0).1, Val::Percent(0.0));
        }

        #[test]
        fn a_chosen_wide_scan_row_shows_its_actions_in_the_side_menu() {
            let mut app = app_with_map();
            *app.world_mut().resource_mut::<InputMode>() = map_mode();
            {
                let mut state = app.world_mut().resource_mut::<MapScreenState>();
                state.mode = MapSubMode::WideScan;
                state.widescan_action = Some(0);
            }
            app.world_mut()
                .run_system_once(update_map_side_menu)
                .unwrap();
            assert_eq!(
                side_menu_text(app.world_mut()),
                vec![
                    ("Track".to_string(), true),
                    ("Remote Scan".to_string(), false)
                ]
            );

            app.world_mut()
                .resource_mut::<MapScreenState>()
                .widescan_action = None;
            app.world_mut()
                .run_system_once(update_map_side_menu)
                .unwrap();
            assert_eq!(side_menu_text(app.world_mut()).len(), 3);
        }

        #[test]
        fn the_map_menu_stays_open_beside_the_wide_scan_list() {
            let mut app = app_with_map();
            *app.world_mut().resource_mut::<InputMode>() = map_mode();
            app.world_mut()
                .run_system_once(update_map_side_menu)
                .unwrap();
            // The command list itself is the side menu, with the cursor on its row.
            assert_eq!(side_menu_display(app.world_mut()), Display::Flex);
            assert_eq!(
                side_menu_text(app.world_mut())[0],
                ("Markers".to_string(), true)
            );

            app.world_mut().resource_mut::<MapScreenState>().mode = MapSubMode::WideScan;
            app.world_mut()
                .run_system_once(update_map_side_menu)
                .unwrap();
            assert_eq!(side_menu_display(app.world_mut()), Display::Flex);
            let world = app.world_mut();
            assert_eq!(
                side_menu_text(world),
                vec![
                    ("Markers".to_string(), false),
                    ("Wide Scan".to_string(), true),
                    ("Change Map".to_string(), false),
                ]
            );

            *app.world_mut().resource_mut::<InputMode>() = InputMode::World;
            app.world_mut()
                .run_system_once(update_map_side_menu)
                .unwrap();
            assert_eq!(side_menu_display(app.world_mut()), Display::None);
        }

        fn placed_dot_node(world: &mut World) -> Node {
            world
                .query::<(&MapPlacedMarker, &Node)>()
                .iter(world)
                .find(|(m, _)| m.slot == 0)
                .expect("slot-0 dot spawned")
                .1
                .clone()
        }

        fn placed_label(world: &mut World) -> String {
            world
                .query::<(&MapPlacedLabel, &Text)>()
                .iter(world)
                .find(|(l, _)| l.slot == 0)
                .expect("slot-0 label spawned")
                .1
                 .0
                .clone()
        }

        fn val_percent(v: &Val) -> Option<f32> {
            match v {
                Val::Percent(p) => Some(*p),
                _ => None,
            }
        }

        #[test]
        fn map_spawns_hidden_and_stays_there_without_opening() {
            let mut app = app_with_map();
            run_draw(&mut app);
            assert_eq!(root_display(app.world_mut()), Display::None);
            assert_eq!(panel_display(app.world_mut()), Display::None);
        }

        #[test]
        fn event503_map_beat_draws_the_map_with_ailevia_marker() {
            let mut app = app_with_map();
            {
                let mut state = app.world_mut().resource_mut::<SceneState>();
                state.snapshot.zone_id = Some(230);
            }
            app.world_mut().insert_resource(map_mode());
            let mut markers = app.world_mut().resource_mut::<MapMarkers>();
            markers.by_zone.insert(
                230,
                vec![MapMarker::at(
                    Vec3 {
                        x: AILEVIA_X,
                        y: 0.0,
                        z: AILEVIA_Z,
                    },
                    "Ailevia",
                )],
            );
            app.world_mut().resource_mut::<MapView>().visible_aabb = Some(test_aabb());
            run_draw(&mut app);

            assert_eq!(
                root_display(app.world_mut()),
                Display::Flex,
                "map root must flip visible"
            );
            assert_eq!(
                side_menu_display(app.world_mut()),
                Display::Flex,
                "command menu must draw"
            );

            let dot = placed_dot_node(app.world_mut());
            assert_eq!(dot.display, Display::Flex, "Ailevia's dot must draw");
            let left = val_percent(&dot.left).expect("percent-placed dot");
            let top = val_percent(&dot.top).expect("percent-placed dot");
            assert!(
                (left - 39.736).abs() < 1e-3,
                "dot left: (-10.264 + 50) / 100 in the test window, got {left}"
            );
            assert!(
                (top - 49.637).abs() < 1e-3,
                "dot top: (-0.363 + 50) / 100 in the test window, got {top}"
            );
            assert_eq!(placed_label(app.world_mut()), "Ailevia");
        }

        /// Event 503's A6 HIDE_HUD is live through the map beat; the reference 0x67 only
        /// repositions the event-message boxes and sets CompassDraw
        /// (research/XiEvents/OpCodes/0x0067.md), so both map roots must survive
        /// `apply_hud_hidden` while a plain HUD root hides.
        #[test]
        fn cutscene_hud_hide_keeps_the_map_roots_visible() {
            use kuluu_render_ui::hud_hide::{apply_hud_hidden, HudHidden, HudHideStash};
            let mut app = app_with_map();
            app.init_resource::<HudHidden>()
                .init_resource::<HudHideStash>();

            // Node requires Visibility (bevy_ui ui_node.rs #[require]), so the map
            // roots carry a default Inherited in any world — same as live.
            let root = app
                .world_mut()
                .query_filtered::<Entity, With<MapScreenRoot>>()
                .iter(app.world())
                .next()
                .expect("map root");
            let panel = app
                .world_mut()
                .query_filtered::<Entity, With<MapPanelRoot>>()
                .iter(app.world())
                .next()
                .expect("panel root");
            assert!(app.world().get::<Visibility>(root).is_some());
            let plain_root = app
                .world_mut()
                .spawn((Node::default(), Visibility::Inherited))
                .id();

            app.world_mut().resource_mut::<HudHidden>().cutscene = true;
            app.world_mut().run_system_once(apply_hud_hidden).unwrap();

            assert_eq!(
                *app.world()
                    .get::<Visibility>(root)
                    .expect("map root visibility"),
                Visibility::Inherited,
                "retail's 0x67 does not hide the event-opened map"
            );
            assert_eq!(
                *app.world()
                    .get::<Visibility>(panel)
                    .expect("panel root visibility"),
                Visibility::Inherited,
                "the command panel belongs to the map window"
            );
            let plain_vis = *app
                .world()
                .get::<Visibility>(plain_root)
                .expect("plain root visibility");
            assert_eq!(plain_vis, Visibility::Hidden, "plain HUD roots still hide");
        }

        #[test]
        fn closing_the_map_hides_it_again() {
            let mut app = app_with_map();
            {
                let mut state = app.world_mut().resource_mut::<SceneState>();
                state.snapshot.zone_id = Some(230);
            }
            app.world_mut().insert_resource(map_mode());
            let mut markers = app.world_mut().resource_mut::<MapMarkers>();
            markers.by_zone.insert(
                230,
                vec![MapMarker::at(
                    Vec3 {
                        x: AILEVIA_X,
                        y: 0.0,
                        z: AILEVIA_Z,
                    },
                    "Ailevia",
                )],
            );
            app.world_mut().resource_mut::<MapView>().visible_aabb = Some(test_aabb());
            run_draw(&mut app);
            assert_eq!(root_display(app.world_mut()), Display::Flex);

            app.world_mut()
                .insert_resource(InputMode::Menu(MenuStack::root()));
            run_draw(&mut app);

            assert_eq!(
                root_display(app.world_mut()),
                Display::None,
                "map must hide on close (map_closed pops to the root menu level)"
            );
            assert_eq!(panel_display(app.world_mut()), Display::None);
            let dot = placed_dot_node(app.world_mut());
            assert_eq!(dot.display, Display::None, "placed dots hide with the map");
        }
    }
}
