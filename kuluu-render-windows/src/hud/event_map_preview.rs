//! The map an event menu shows behind itself for the row under its cursor.
//!
//! A Home Point favorite row names a map marker. The reference draws the
//! marker's map behind the event menu, with the marker's name beside it and
//! the area name in the top bar (docs/home-point-menu-observations.json). The
//! event menu keeps the keys; this view takes no input.
//!
//! The view follows the dialog cursor each frame. It therefore closes with the
//! menu, the event, the zone and the session without a cleanup of its own.

use std::path::PathBuf;
use std::sync::Arc;

use bevy::prelude::*;
use ffxi_dat::map_marker::{MapMarkerTable, MAP_MARKER_FILE_ID};
use kuluu_snapshot::EventMapMarker;

use crate::hud::layout::{HudPlace, HudRegion};
use crate::hud::map_teleport_markers::{eschan_parts, BLEND_GAMMA, ESCHAN_PORTAL, ICON_BOX};
use crate::hud::style::{self, pt, theme};
use crate::minimap::retail::{load_zone_map_image, MapCalibration, MapOwnership, MinimapDatRoot};
use crate::minimap::{MapImagePlacement, MinimapAabb};
use kuluu_render_core::components::{InGameEntity, IsSelf};
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_ui::hud_hide::HudHideExempt;
use kuluu_render_ui::input_mode::InputMode;

/// Where the marker sits on the window, as a fraction of its width and height.
/// The reference drew the one observed marker here; the image was as wide as
/// the window and was not held at the window edge.
const MARKER_ANCHOR: Vec2 = Vec2::new(425.0 / 1280.0, 284.0 / 720.0);

/// Where a Survival Guide marker sits on the window. The reference drew the
/// observed guide here (docs/survival-guide-cancel-paths-paired-observations-d933-w15-20261213.json).
const GUIDE_MARKER_ANCHOR: Vec2 = Vec2::new(445.0 / 1280.0, 321.0 / 720.0);

/// How long the sheet takes to leave after the event ends with it on screen.
/// The reference fades it linearly over ten frames at 30 a second; a cursor
/// move to a row without a map removes it at once, and it arrives at once
/// (docs/home-point-preview-paired-observations-implement-b978-w39-20261223.json).
const FADE_OUT_SECS: f32 = 10.0 / 30.0;

/// The brightness the reference draws a Home Point sheet at, against the map
/// image itself (the same record).
const HOME_POINT_SHEET_SHADE: Color = Color::srgb_u8(170, 170, 170);

/// The reference lets a little of the scene through the map of a portal sheet,
/// though not through the black beside it: about a twentieth of the scene in
/// linear light (docs/event-map-query-observations.md). The map texture's own
/// alpha, a dithered half, is replaced by this one, and the tint keeps the
/// brightness the sheet has over black.
const PORTAL_SHEET_ALPHA: u8 = 242;
const PORTAL_SHEET_SHADE: Color = Color::srgb_u8(127, 127, 127);

/// The pulse of the crystal of an unregistered Home Point, and of its label: a
/// linear rise, then a linear fall, with no hold
/// (docs/home-point-preview-crystal-rule-implement-084c-w27-20261224.json).
const PULSE_PERIOD_SECS: f32 = 1.85;
const PULSE_RISE_SECS: f32 = 0.36;
/// The record puts the lowest alpha between 0 and 0.09 of the full draw.
const PULSE_FLOOR: f32 = 0.05;

/// Where the faint character-name watermark sits, as a fraction of the window.
const WATERMARK_ANCHOR: Vec2 = Vec2::new(0.43, 0.37);

const HOME_POINT_CATEGORY: u16 = 0;
const SURVIVAL_GUIDE_CATEGORY: u16 = 2;
/// The Beginner markers are always registered. The reference draws them as
/// a yellow-green tick on the Survival Guide sheet.
pub(crate) const BEGINNER_CATEGORY: u16 = 4;
const ATMOS_CATEGORY: u16 = 6;
pub(crate) const UP_CATEGORY: u16 = 7;
pub(crate) const DOWN_CATEGORY: u16 = 8;

/// Other markers drawn as ticks beside the hovered one. The November install
/// places at most this many markers of the tick categories on a map that has a
/// Home Point.
const MAX_TICKS: usize = 8;

/// Eschan Portal icons on one sheet. The November install places at most 15 on
/// one map (Escha - Ru'Aun).
const MAX_PORTALS: usize = 16;

/// From a portal's map point to the left edge of its label.
const PORTAL_LABEL_OFFSET: f32 = ICON_BOX * 0.5 + 2.0;

/// The name the reference draws beside a marker of `category`. Only the
/// categories the event menus preview have one.
fn category_label(category: u16) -> &'static str {
    match category {
        HOME_POINT_CATEGORY => "Home Point",
        SURVIVAL_GUIDE_CATEGORY => "Survival Guide",
        ESCHAN_PORTAL => "Eschan Portal",
        _ => "",
    }
}

fn marker_anchor(category: u16) -> Vec2 {
    if category == SURVIVAL_GUIDE_CATEGORY {
        GUIDE_MARKER_ANCHOR
    } else {
        MARKER_ANCHOR
    }
}

/// The alpha of a pulsing draw, `secs` seconds into the client's clock. Every
/// unregistered crystal reads the one clock, so they pulse in phase. Unverified
/// lead: whether the reference restarts the phase on open or on a row change is
/// not recorded; Kuluu does not restart it.
fn pulse_alpha(secs: f64) -> f32 {
    let at = (secs % f64::from(PULSE_PERIOD_SECS)) as f32;
    let level = if at < PULSE_RISE_SECS {
        at / PULSE_RISE_SECS
    } else {
        1.0 - (at - PULSE_RISE_SECS) / (PULSE_PERIOD_SECS - PULSE_RISE_SECS)
    };
    PULSE_FLOOR + (1.0 - PULSE_FLOOR) * level
}

/// Draws the map preview of an event menu row. It reads the map data of the
/// minimap DAT backend and shows nothing without it.
pub struct EventMapPreviewPlugin;

impl Plugin for EventMapPreviewPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<EventMapPreview>().add_systems(
            Update,
            (
                follow_dialog_cursor,
                load_preview_map,
                spawn_preview_when_first_shown,
                draw_preview_map,
                draw_preview_portals,
                fade_preview,
            )
                .chain()
                .in_set(EventMapPreviewSet)
                .before(crate::hud::menu_help_bar::MenuHelpContentSet),
        );
    }
}

/// The systems that decide and draw the preview. The help bar reads
/// [`EventMapPreview`] after this set.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct EventMapPreviewSet;

/// The preview on screen, for the views that describe it.
#[derive(Resource, Default)]
pub struct EventMapPreview {
    /// The marker of the row under the dialog cursor.
    marker: Option<EventMapMarker>,
    /// The marker the last load ran for, shown or not.
    resolved: Option<EventMapMarker>,
    /// The registration masks the shown ticks were chosen with.
    masks_used: Option<kuluu_snapshot::MapMarkerMasks>,
    shown: Option<ShownMap>,
    /// The last preview request that named a map the player does not own.
    denied: Option<DeniedPreview>,
    denied_key: Option<u16>,
    refusals: u32,
    watermark_name: String,
    data: Option<(PathBuf, Arc<PreviewData>)>,
    /// Seconds since the event closed with the sheet shown.
    fading: Option<f32>,
}

/// What the install says about markers and areas.
struct PreviewData {
    markers: MapMarkerTable,
    /// Area names by zone id; empty when the install has no table.
    areas: Vec<String>,
}

/// Why a preview request drew no map.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DenyReason {
    /// The player lacks the map's key item.
    MissingKeyItem,
    /// The marker has no place on any map, so the area has no map to show.
    NoAreaMap,
}

/// A preview request that drew no map. `request` counts refusals, so each
/// request prints its notice once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeniedPreview {
    pub zone: u16,
    pub request: u32,
    pub reason: DenyReason,
}

impl EventMapPreview {
    /// Records a refused request: no map, one notice per request.
    pub fn refuse(&mut self, zone: u16, key_item: Option<u16>) {
        self.deny(zone, DenyReason::MissingKeyItem);
        self.denied_key = key_item;
    }

    /// Records a request whose marker sits on no map: the reference words it
    /// as "no map for this area", not as a missing key item.
    pub fn refuse_no_area_map(&mut self, zone: u16) {
        self.deny(zone, DenyReason::NoAreaMap);
        self.denied_key = None;
    }

    fn deny(&mut self, zone: u16, reason: DenyReason) {
        self.refusals += 1;
        self.denied = Some(DeniedPreview {
            zone,
            request: self.refusals,
            reason,
        });
    }

    /// Gaining the refused map's key item re-evaluates the row.
    fn recheck(&mut self, key_items: &[u16]) {
        if self.denied_key.is_some_and(|key| key_items.contains(&key)) {
            self.denied_key = None;
            self.resolved = None;
        }
    }

    /// The sheet's opacity: 1 until the closing fade.
    pub fn opacity(&self) -> f32 {
        self.fading
            .map_or(1.0, |secs| (1.0 - secs / FADE_OUT_SECS).clamp(0.0, 1.0))
    }

    /// The marker of the row under the dialog cursor.
    pub fn marker(&self) -> Option<EventMapMarker> {
        self.marker
    }

    /// The refusal of the preview request now under the cursor, if any.
    pub fn denied(&self) -> Option<DeniedPreview> {
        self.denied
    }

    /// The zone whose map is drawn now.
    pub fn zone(&self) -> Option<u16> {
        self.shown.as_ref().map(|shown| shown.map.0)
    }

    /// The install's name of that zone's area.
    pub fn area_name(&self) -> Option<&str> {
        self.shown.as_ref()?.area.as_deref()
    }
}

struct ShownMap {
    /// The zone and the index of the map in the zone's map list.
    map: (u16, u8),
    image: Handle<Image>,
    full: MinimapAabb,
    /// The marker on the map plane.
    focus: Vec2,
    /// The window anchor of `focus`.
    anchor: Vec2,
    label: &'static str,
    area: Option<String>,
    /// The other markers of the map drawn as ticks.
    others: Vec<SheetTick>,
    /// The hovered marker and its label pulse: its registration bit is clear.
    pulses: bool,
    /// The name drawn faintly over the sheet. Only the Survival Guide preview
    /// draws it.
    watermark: bool,
    /// The sheet's brightness.
    shade: Color,
    /// The Eschan Portal icons of the map, the hovered one included. Empty for
    /// every other category.
    portals: Vec<SheetPortal>,
}

#[derive(Component)]
struct PreviewRoot;

#[derive(Component)]
struct PreviewBackdrop;

/// The player's own bead on the sheet. The Map screen's marker system leaves
/// it alone.
#[derive(Component)]
pub(crate) struct PreviewSelfMarker;

#[derive(Component)]
struct PreviewImage;

#[derive(Component)]
struct PreviewMarker;

#[derive(Component)]
struct PreviewLabel;

#[derive(Component)]
struct PreviewCrystal;

/// An Eschan Portal icon on the sheet: its place on the map plane and whether
/// its registration bit is clear.
#[derive(Debug, Clone, Copy, PartialEq)]
struct SheetPortal {
    at: Vec2,
    pulses: bool,
}

/// Sets the alpha of the RGBA8 texels of a portal sheet's map image.
fn let_scene_through(texels: &mut [u8]) {
    for texel in texels.as_chunks_mut::<4>().0 {
        texel[3] = PORTAL_SHEET_ALPHA;
    }
}

/// Every Eschan Portal of one map. The reference draws the unregistered ones
/// too, and they pulse (the paired record in
/// docs/event-map-query-observations.md).
fn sheet_portals(
    markers: &MapMarkerTable,
    zone: u16,
    sub_map: u8,
    masks: &kuluu_snapshot::MapMarkerMasks,
) -> Vec<SheetPortal> {
    markers
        .on_map(ESCHAN_PORTAL, zone, sub_map)
        .map(|portal| SheetPortal {
            at: Vec2::new(portal.position[0], -portal.position[1]),
            pulses: !masks.registered(ESCHAN_PORTAL, u16::from(portal.registration_bit)),
        })
        .take(MAX_PORTALS)
        .collect()
}

/// A tick on the sheet: its place on the map plane and its colour.
#[derive(Debug, Clone, Copy, PartialEq)]
struct SheetTick {
    at: Vec2,
    color: Color,
    pulses: bool,
}

/// The ticks a sheet shows besides the hovered marker: each Home Point in
/// blue, then each Beginner marker in yellow-green, then each Up and Down
/// marker in teal, then each Atmos marker in tan. The order is a choice: no
/// observed sheet has two of these ticks on one spot.
///
/// A Home Point sheet (`all_home_points`) draws every Home Point of the map,
/// and the unregistered ones pulse
/// (docs/home-point-preview-crystal-rule-implement-084c-w27-20261224.json).
/// A Survival Guide sheet draws the registered ones only.
fn sheet_ticks(
    markers: &MapMarkerTable,
    zone: u16,
    sub_map: u8,
    masks: &kuluu_snapshot::MapMarkerMasks,
    all_home_points: bool,
) -> Vec<SheetTick> {
    let tick = |other: &ffxi_dat::map_marker::MapMarker, color| SheetTick {
        // The map plane is Bevy X and Z; the game's Z axis points the other way.
        at: Vec2::new(other.position[0], -other.position[1]),
        color,
        pulses: false,
    };
    let home_points = markers
        .on_map(HOME_POINT_CATEGORY, zone, sub_map)
        .filter_map(|other| {
            let registered = masks.registered(HOME_POINT_CATEGORY, other.id);
            (registered || all_home_points).then(|| SheetTick {
                pulses: !registered,
                ..tick(other, TICK_BLUE)
            })
        });
    let beginners = markers
        .on_map(BEGINNER_CATEGORY, zone, sub_map)
        .filter(|other| masks.registered(BEGINNER_CATEGORY, other.id))
        .map(|other| tick(other, TICK_YELLOW_GREEN));
    let ups = markers
        .on_map(UP_CATEGORY, zone, sub_map)
        .filter(|other| masks.registered(UP_CATEGORY, other.id))
        .map(|other| tick(other, TICK_TEAL));
    let downs = markers
        .on_map(DOWN_CATEGORY, zone, sub_map)
        .filter(|other| masks.registered(DOWN_CATEGORY, other.id))
        .map(|other| tick(other, TICK_TEAL));
    let atmos = markers
        .on_map(ATMOS_CATEGORY, zone, sub_map)
        .filter(|other| masks.registered(ATMOS_CATEGORY, other.id))
        .map(|other| tick(other, TICK_TAN));
    home_points
        .chain(beginners)
        .chain(ups)
        .chain(downs)
        .chain(atmos)
        .take(MAX_TICKS)
        .collect()
}

/// One of [`MAX_TICKS`] ticks for the markers beside the hovered one.
#[derive(Component)]
struct PreviewTick(usize);

#[derive(Component)]
struct PreviewWatermark;

/// One of [`MAX_PORTALS`] Eschan Portal icons.
#[derive(Component)]
struct PreviewPortal(usize);

/// A shape of the portal icon [`PreviewPortal`] `index`, at full strength.
#[derive(Component)]
struct PreviewPortalPart {
    index: usize,
    fill: Color,
    edge: Color,
}

fn spawn_portal_icons(root: &mut ChildSpawnerCommands) {
    for index in 0..MAX_PORTALS {
        root.spawn((
            PreviewPortal(index),
            Node {
                display: Display::None,
                position_type: PositionType::Absolute,
                width: pt(ICON_BOX),
                height: pt(ICON_BOX),
                margin: UiRect {
                    left: pt(-ICON_BOX * 0.5),
                    top: pt(-ICON_BOX * 0.5),
                    ..default()
                },
                ..default()
            },
        ))
        .with_children(|icon| {
            for (node, fill, edge, turn) in eschan_parts() {
                icon.spawn((
                    PreviewPortalPart { index, fill, edge },
                    node,
                    turn,
                    BackgroundColor(Color::NONE),
                    BorderColor::all(Color::NONE),
                ));
            }
        });
    }
}

/// The view exists from the first preview of a game session. The host
/// despawns it with the other `InGameEntity` roots.
fn spawn_preview_when_first_shown(
    mut commands: Commands,
    preview: Res<EventMapPreview>,
    root_q: Query<(), With<PreviewRoot>>,
    mut images: ResMut<Assets<Image>>,
) {
    if preview.shown.is_none() || !root_q.is_empty() {
        return;
    }
    let placeholder = crate::hud::item_ui::transparent_placeholder(&mut images);
    let layer = || Node {
        position_type: PositionType::Absolute,
        width: Val::Percent(100.0),
        height: Val::Percent(100.0),
        ..default()
    };
    commands
        .spawn((
            InGameEntity,
            PreviewRoot,
            // An event draws this map; hiding the HUD for the event keeps it.
            HudHideExempt,
            HudPlace::at(HudRegion::Window),
            Node {
                display: Display::None,
                overflow: Overflow::clip(),
                ..layer()
            },
            // Under the Map screen, so the event menu and the log draw above.
            ZIndex(style::WINDOW_Z - 3),
        ))
        .with_children(|root| {
            root.spawn((
                layer(),
                // The preview hides the scene, unlike the see-through Map screen.
                PreviewBackdrop,
                BackgroundColor(Color::BLACK),
            ));
            root.spawn((
                PreviewImage,
                ImageNode {
                    image: placeholder,
                    // Stretch keeps the picture on the percent-placed node.
                    image_mode: NodeImageMode::Stretch,
                    ..default()
                },
                layer(),
                // Fills the window beside the image where no backdrop lies
                // under it.
                Outline::new(Val::VMax(100.0), Val::ZERO, Color::NONE),
            ));
            root.spawn((
                PreviewMarker,
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Percent(MARKER_ANCHOR.x * 100.0),
                    top: Val::Percent(MARKER_ANCHOR.y * 100.0),
                    column_gap: style::space::GUTTER.val(),
                    align_items: AlignItems::Center,
                    ..default()
                },
            ))
            .with_children(|marker| {
                // The reference marks a home point with a small pale crystal
                // and a grey bold oblique name. The crystal here is Kuluu's
                // own: a tall rounded shape in title-text units.
                marker.spawn((
                    PreviewCrystal,
                    Node {
                        width: style::text_size::SMALL.times(0.5).val(),
                        height: style::text_size::SMALL.times(1.3).val(),
                        border: UiRect::all(style::Length::points(1.0).val()),
                        border_radius: BorderRadius::MAX,
                        ..default()
                    },
                    BackgroundColor(theme::TEXT),
                    BorderColor::all(theme::FAINT),
                ));
                marker.spawn((
                    PreviewLabel,
                    crate::hud::typography::MenuLabelFace,
                    Text::new(""),
                    style::text_font(style::text_size::BODY),
                    TextColor(theme::FAINT),
                    style::text_outline(),
                ));
            });
            for index in 0..MAX_TICKS {
                root.spawn((
                    PreviewTick(index),
                    tick_node(Display::None),
                    BackgroundColor(TICK_BLUE),
                    BorderColor::all(Color::WHITE),
                ));
            }
            spawn_portal_icons(root);
            crate::hud::map_screen::spawn_preview_self_marker(root);
            root.spawn((
                PreviewWatermark,
                Node {
                    display: Display::None,
                    position_type: PositionType::Absolute,
                    left: Val::Percent(WATERMARK_ANCHOR.x * 100.0),
                    top: Val::Percent(WATERMARK_ANCHOR.y * 100.0),
                    ..default()
                },
                Text::new(""),
                style::text_font(style::text_size::NAME.times(2.2)),
                TextColor(theme::TEXT.with_alpha(0.16)),
            ));
        });
}

/// The blue of a marker tick on the sheet.
const TICK_BLUE: Color = theme::PANEL_HIGHLIGHT;

/// The yellow-green of a Beginner marker tick on the sheet.
pub(crate) const TICK_YELLOW_GREEN: Color = Color::Srgba(bevy::color::palettes::css::YELLOW_GREEN);

/// The warm grey of an Atmos marker tick. The reference draws a pale figure
/// near (190, 176, 162); the CSS tan is the nearest named colour.
const TICK_TAN: Color = Color::Srgba(bevy::color::palettes::css::TAN);

/// The teal-blue of an Up or Down marker tick. The reference draws (18, 133, 183); the
/// CSS steel blue is the nearest named colour.
pub(crate) const TICK_TEAL: Color = Color::Srgba(bevy::color::palettes::css::STEEL_BLUE);

/// A small upright tick in title-text units.
fn tick_node(display: Display) -> Node {
    Node {
        display,
        position_type: PositionType::Absolute,
        width: style::text_size::SMALL.times(0.45).val(),
        height: style::text_size::SMALL.times(1.0).val(),
        border: UiRect::all(style::Length::points(0.5).val()),
        border_radius: BorderRadius::MAX,
        ..default()
    }
}

/// Copies the marker of the dialog cursor row into the preview request.
pub fn follow_dialog_cursor(
    mode: Res<InputMode>,
    scene: Res<SceneState>,
    time: Res<Time>,
    mut preview: ResMut<EventMapPreview>,
) {
    let marker = match mode.dialog_cursor() {
        Some(cursor) => scene.snapshot.dialog.as_ref().and_then(|dialog| {
            dialog
                .map_rows
                .get(cursor.cursor as usize)
                .copied()
                .flatten()
        }),
        _ => None,
    };
    let closed = mode.dialog_cursor().is_none() || scene.snapshot.dialog.is_none();
    if marker.is_none() && closed && preview.shown.is_some() {
        let secs = preview.fading.map_or(0.0, |secs| secs + time.delta_secs());
        if secs < FADE_OUT_SECS {
            preview.fading = Some(secs);
            return;
        }
    }
    if preview.fading.is_some() {
        preview.fading = None;
    }
    if preview.marker != marker {
        preview.marker = marker;
    }
}

fn load_preview_map(
    mut preview: ResMut<EventMapPreview>,
    dat_root: Option<Res<MinimapDatRoot>>,
    calib: Option<ResMut<MapCalibration>>,
    mut images: ResMut<Assets<Image>>,
    scene: Res<SceneState>,
) {
    let key_items = &scene.snapshot.key_items;
    // Gaining the refused map's key item re-evaluates the row.
    preview.recheck(key_items);
    // Masks that arrive after the load re-choose the ticks.
    let masks_changed = preview.masks_used != scene.snapshot.map_marker_masks;
    if preview.marker == preview.resolved && !masks_changed {
        return;
    }
    preview.masks_used = scene.snapshot.map_marker_masks;
    if preview.marker == preview.resolved && preview.shown.is_none() {
        return;
    }
    let marker = preview.marker;
    preview.resolved = marker;
    preview.denied = None;
    preview.denied_key = None;
    let previous = preview.shown.take();
    let (Some(marker), Some(dat_root), Some(mut calib)) = (marker, dat_root, calib) else {
        return;
    };
    let Some(root) = dat_root.0.as_ref() else {
        return;
    };
    let Some(data) = preview_data(&mut preview, root) else {
        return;
    };
    let Some(entry) = data.markers.find(marker.category, marker.id) else {
        return;
    };
    // Reisenjima's Ethereal Ingress #7 to #9 markers sit at the origin of
    // sub-map 0, which the zone has no map for. The reference prints the
    // area refusal for each; the six placed ones print the key item line
    // (docs/transport-paired-observations-implement-3471-w222-20261221.json).
    if entry.position == [0.0, 0.0] {
        preview.refuse_no_area_map(entry.zone);
        return;
    }
    let map = (entry.zone, entry.sub_map);
    let record = calib
        .ensure_dll(root.root())
        .and_then(|dll| dll.zone_map_of_marker(entry.zone, entry.sub_map));
    let ownership = MapOwnership::of(record.as_ref(), key_items);
    if ownership.no_map {
        preview.refuse(entry.zone, ownership.key_item);
        return;
    }
    let is_portal = marker.category == ESCHAN_PORTAL;
    let loaded = match previous {
        Some(shown) if shown.map == map => Some((shown.image, shown.full)),
        _ => record
            .and_then(|record| load_zone_map_image(root, &record, &mut images))
            .inspect(|(image, _)| {
                if !is_portal {
                    return;
                }
                if let Some(mut image) = images.get_mut(image) {
                    if let Some(texels) = image.data.as_mut() {
                        let_scene_through(texels);
                    }
                }
            }),
    };
    let Some((image, full)) = loaded else {
        return;
    };
    // The map plane is Bevy X and Z; the game's Z axis points the other way.
    let focus = Vec2::new(entry.position[0], -entry.position[1]);
    let is_guide = marker.category == SURVIVAL_GUIDE_CATEGORY;
    let self_name = scene
        .snapshot
        .self_char_id
        .and_then(|id| scene.snapshot.entities.iter().find(|e| e.id == id))
        .and_then(|e| e.name.clone())
        .unwrap_or_default();
    // The registration bits are the s2c 0x063 type 6 mask block, which reads as
    // all clear until it arrives. The bit index of a Home Point is its marker
    // id.
    let masks = scene.snapshot.map_marker_masks.unwrap_or_default();
    let portals = if is_portal {
        sheet_portals(&data.markers, entry.zone, entry.sub_map, &masks)
    } else {
        Vec::new()
    };
    let mut others = if is_portal {
        Vec::new()
    } else {
        sheet_ticks(&data.markers, entry.zone, entry.sub_map, &masks, !is_guide)
    };
    if !is_guide {
        // A Home Point sheet draws its other crystals pale, like the hovered one.
        others.retain(|tick| tick.at != focus);
        for tick in others.iter_mut().filter(|tick| tick.color == TICK_BLUE) {
            tick.color = theme::TEXT;
        }
    }
    preview.shown = Some(ShownMap {
        map,
        image,
        full,
        focus,
        anchor: marker_anchor(marker.category),
        others,
        pulses: !is_guide
            && !masks.registered(
                marker.category,
                if is_portal {
                    u16::from(entry.registration_bit)
                } else {
                    marker.id
                },
            ),
        watermark: is_guide && !self_name.is_empty(),
        shade: if is_guide {
            Color::WHITE
        } else if is_portal {
            PORTAL_SHEET_SHADE
        } else {
            HOME_POINT_SHEET_SHADE
        },
        area: data
            .areas
            .get(usize::from(entry.zone))
            .filter(|name| !name.is_empty())
            .cloned(),
        label: category_label(marker.category),
        portals,
    });
    preview.watermark_name = self_name;
}

/// The marker and area tables of the install at `root`, read once for each
/// install.
fn preview_data(
    preview: &mut EventMapPreview,
    root: &ffxi_dat::DatRoot,
) -> Option<Arc<PreviewData>> {
    if let Some((path, data)) = &preview.data {
        if path == root.root() {
            return Some(data.clone());
        }
    }
    let path = root.resolve(MAP_MARKER_FILE_ID).ok()?.path_under(root);
    let data = Arc::new(PreviewData {
        markers: MapMarkerTable::parse(&std::fs::read(path).ok()?)?,
        areas: ffxi_dat::zone_short_names::read_zone_names(root).unwrap_or_default(),
    });
    preview.data = Some((root.root().to_path_buf(), data.clone()));
    Some(data)
}

/// The part of the map plane the window shows: the image is as wide as the
/// window and `focus` sits at `anchor`. `aspect` is window height
/// over width.
fn preview_window(full: MinimapAabb, focus: Vec2, anchor: Vec2, aspect: f32) -> MinimapAabb {
    let span = full.max - full.min;
    let shown = Vec2::new(span.x, span.x * aspect);
    let min = focus - anchor * shown;
    MinimapAabb {
        min,
        max: min + shown,
    }
}

fn draw_preview_map(
    preview: Res<EventMapPreview>,
    scene: Res<SceneState>,
    self_q: Query<&Transform, With<IsSelf>>,
    mut self_marker_q: Query<
        &mut Node,
        (
            With<PreviewSelfMarker>,
            Without<PreviewMarker>,
            Without<PreviewRoot>,
            Without<PreviewImage>,
            Without<PreviewTick>,
            Without<PreviewWatermark>,
        ),
    >,
    mut root_q: Query<(&mut Node, &ComputedNode), With<PreviewRoot>>,
    mut image_q: Query<(&mut ImageNode, &mut Node), (With<PreviewImage>, Without<PreviewRoot>)>,
    mut label_q: Query<&mut Text, (With<PreviewLabel>, Without<PreviewWatermark>)>,
    mut marker_q: Query<
        &mut Node,
        (
            With<PreviewMarker>,
            Without<PreviewRoot>,
            Without<PreviewImage>,
        ),
    >,
    mut tick_q: Query<
        (&PreviewTick, &mut Node),
        (
            Without<PreviewMarker>,
            Without<PreviewRoot>,
            Without<PreviewImage>,
            Without<PreviewCrystal>,
            Without<PreviewWatermark>,
        ),
    >,
    mut watermark_q: Query<
        (&mut Node, &mut Text),
        (
            With<PreviewWatermark>,
            Without<PreviewMarker>,
            Without<PreviewRoot>,
            Without<PreviewImage>,
            Without<PreviewCrystal>,
            Without<PreviewTick>,
        ),
    >,
) {
    let Ok((mut root, computed)) = root_q.single_mut() else {
        return;
    };
    let display = if preview.shown.is_some() {
        Display::Flex
    } else {
        Display::None
    };
    if root.display != display {
        root.display = display;
    }
    let Some(shown) = &preview.shown else {
        return;
    };
    let size = computed.size();
    if size.x <= 0.0 || size.y <= 0.0 {
        return;
    }
    if let Ok((mut image, mut node)) = image_q.single_mut() {
        if image.image != shown.image {
            image.image = shown.image.clone();
        }
        let window = preview_window(shown.full, shown.focus, shown.anchor, size.y / size.x);
        MapImagePlacement::of(shown.full, window)
            .unwrap_or(MapImagePlacement::FILL)
            .apply(&mut node);
        let span = window.max - window.min;
        for (tick, mut node) in &mut tick_q {
            let display = match shown.others.get(tick.0) {
                Some(other) => {
                    let pct = (other.at - window.min) / span * 100.0;
                    node.left = Val::Percent(pct.x);
                    node.top = Val::Percent(pct.y);
                    Display::Flex
                }
                None => Display::None,
            };
            node.display = display;
        }
        // Only the zone the player stands in has a live position. No other
        // player appears on the sheet.
        let at = (scene.snapshot.zone_id == Some(shown.map.0))
            .then(|| self_q.single().ok())
            .flatten()
            .map(|t| (t.translation.xz() - window.min) / span);
        for mut node in &mut self_marker_q {
            crate::hud::map_screen::set_overlay_marker(&mut node, at);
        }
    }
    if let Ok(mut node) = marker_q.single_mut() {
        node.left = Val::Percent(shown.anchor.x * 100.0);
        node.top = Val::Percent(shown.anchor.y * 100.0);
    }
    if let Ok((mut node, mut text)) = watermark_q.single_mut() {
        let display = if shown.watermark {
            Display::Flex
        } else {
            Display::None
        };
        node.display = display;
        if text.0 != preview.watermark_name {
            text.0 = preview.watermark_name.clone();
        }
    }
    if let Ok(mut label) = label_q.single_mut() {
        if label.0 != shown.label {
            label.0 = shown.label.to_string();
        }
    }
}

/// Places the portal icons, and puts the label beside the hovered one in place
/// of the crystal.
fn draw_preview_portals(
    preview: Res<EventMapPreview>,
    root_q: Query<&ComputedNode, With<PreviewRoot>>,
    mut portal_q: Query<(&PreviewPortal, &mut Node)>,
    mut marker_q: Query<&mut Node, (With<PreviewMarker>, Without<PreviewPortal>)>,
    mut crystal_q: Query<
        &mut Node,
        (
            With<PreviewCrystal>,
            Without<PreviewMarker>,
            Without<PreviewPortal>,
        ),
    >,
) {
    let (Some(shown), Ok(computed)) = (&preview.shown, root_q.single()) else {
        return;
    };
    let size = computed.size();
    if size.x <= 0.0 || size.y <= 0.0 {
        return;
    }
    let window = preview_window(shown.full, shown.focus, shown.anchor, size.y / size.x);
    let span = window.max - window.min;
    for (portal, mut node) in &mut portal_q {
        let mut want = node.clone();
        match shown.portals.get(portal.0) {
            Some(at) => {
                let pct = (at.at - window.min) / span * 100.0;
                want.left = Val::Percent(pct.x);
                want.top = Val::Percent(pct.y);
                want.display = Display::Flex;
            }
            None => want.display = Display::None,
        }
        node.set_if_neq(want);
    }
    let portal = !shown.portals.is_empty();
    for mut node in &mut marker_q {
        let mut want = node.clone();
        // A zero-height row centres the label on the map point.
        want.height = if portal { pt(0.0) } else { Val::Auto };
        want.margin = UiRect::left(if portal {
            pt(PORTAL_LABEL_OFFSET)
        } else {
            Val::ZERO
        });
        node.set_if_neq(want);
    }
    for mut node in &mut crystal_q {
        let mut want = node.clone();
        want.display = if portal { Display::None } else { Display::Flex };
        node.set_if_neq(want);
    }
}

type BackdropOnly = (
    With<PreviewBackdrop>,
    Without<PreviewCrystal>,
    Without<PreviewTick>,
);

/// Colours every part of the sheet: its shade, the closing fade and the pulse.
fn fade_preview(
    preview: Res<EventMapPreview>,
    time: Res<Time>,
    mut backdrop_q: Query<&mut BackgroundColor, BackdropOnly>,
    mut image_q: Query<(&mut ImageNode, &mut Outline), With<PreviewImage>>,
    mut crystal_q: Query<
        (&mut BackgroundColor, &mut BorderColor),
        (With<PreviewCrystal>, Without<PreviewTick>),
    >,
    mut tick_q: Query<
        (&PreviewTick, &mut BackgroundColor, &mut BorderColor),
        (Without<PreviewCrystal>, Without<PreviewBackdrop>),
    >,
    mut label_q: Query<(&mut TextColor, &mut TextShadow), With<PreviewLabel>>,
    mut portal_q: Query<
        (&PreviewPortalPart, &mut BackgroundColor, &mut BorderColor),
        (
            Without<PreviewCrystal>,
            Without<PreviewTick>,
            Without<PreviewBackdrop>,
        ),
    >,
    mut watermark_q: Query<&mut TextColor, (With<PreviewWatermark>, Without<PreviewLabel>)>,
) {
    let Some(shown) = &preview.shown else {
        return;
    };
    let alpha = preview.opacity();
    let faded = |color: Color| color.with_alpha(color.alpha() * alpha);
    let pulse = pulse_alpha(time.elapsed_secs_f64());
    let pulsed = |color: Color, pulses: bool| {
        let color = faded(color);
        color.with_alpha(color.alpha() * if pulses { pulse } else { 1.0 })
    };
    // A portal sheet blends like the Full Map's icons, label included.
    let portal = !shown.portals.is_empty();
    let pulsed_portal = |color: Color, pulses: bool| {
        let color = faded(color);
        let level = if pulses { pulse.powf(BLEND_GAMMA) } else { 1.0 };
        color.with_alpha(color.alpha() * level)
    };
    for (part, mut fill, mut rim) in &mut portal_q {
        if let Some(at) = shown.portals.get(part.index) {
            fill.set_if_neq(BackgroundColor(pulsed_portal(part.fill, at.pulses)));
            rim.set_if_neq(BorderColor::all(pulsed_portal(part.edge, at.pulses)));
        }
    }
    for mut fill in &mut backdrop_q {
        let black = if portal { Color::NONE } else { Color::BLACK };
        fill.set_if_neq(BackgroundColor(faded(black)));
    }
    for (mut image, mut surround) in &mut image_q {
        let want = faded(shown.shade);
        if image.color != want {
            image.color = want;
        }
        let beside = if portal {
            faded(Color::BLACK)
        } else {
            Color::NONE
        };
        if surround.color != beside {
            surround.color = beside;
        }
    }
    for (mut fill, mut rim) in &mut crystal_q {
        let body = if shown.watermark {
            TICK_BLUE
        } else {
            theme::TEXT
        };
        fill.set_if_neq(BackgroundColor(pulsed(body, shown.pulses)));
        rim.set_if_neq(BorderColor::all(pulsed(theme::FAINT, shown.pulses)));
    }
    for (tick, mut fill, mut rim) in &mut tick_q {
        if let Some(other) = shown.others.get(tick.0) {
            fill.set_if_neq(BackgroundColor(pulsed(other.color, other.pulses)));
            rim.set_if_neq(BorderColor::all(pulsed(Color::WHITE, other.pulses)));
        }
    }
    for (mut color, mut shadow) in &mut label_q {
        let level = |color| {
            if portal {
                pulsed_portal(color, shown.pulses)
            } else {
                pulsed(color, shown.pulses)
            }
        };
        color.set_if_neq(TextColor(level(theme::FAINT)));
        let outline = style::text_outline();
        let want = level(outline.color);
        if shadow.color != want {
            shadow.color = want;
        }
    }
    for mut color in &mut watermark_q {
        color.set_if_neq(TextColor(faded(theme::TEXT.with_alpha(0.16))));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_render_ui::input_mode::DialogCursor;

    #[test]
    fn the_marker_sits_at_the_anchor_and_the_image_is_as_wide_as_the_window() {
        let full = MinimapAabb {
            min: Vec2::new(-360.0, -340.0),
            max: Vec2::new(280.0, 300.0),
        };
        let focus = Vec2::new(-85.0, 66.0);
        let aspect = 720.0 / 1280.0;
        let window = preview_window(full, focus, MARKER_ANCHOR, aspect);
        let span = window.max - window.min;
        assert_eq!(span, Vec2::new(640.0, 360.0));
        assert!(((focus - window.min) / span - MARKER_ANCHOR).length() < 1e-5);
        let placement = MapImagePlacement::of(full, window).unwrap();
        assert!((placement.width_pct - 100.0).abs() < 1e-3);
    }

    /// A one-record table of (category, id, zone) entries as the file stores
    /// them: each byte rotated left by 5.
    fn marker_table(entries: &[(u16, u16, u16)]) -> MapMarkerTable {
        let mut bytes = vec![0u8; 0x1400];
        for (slot, (category, id, zone)) in entries.iter().enumerate() {
            let mut entry = [0u8; 20];
            entry[0..2].copy_from_slice(&id.to_le_bytes());
            entry[2..4].copy_from_slice(&category.to_le_bytes());
            entry[4..6].copy_from_slice(&zone.to_le_bytes());
            entry[8..12].copy_from_slice(&10_000i32.to_le_bytes());
            entry[12..16].copy_from_slice(&95_000i32.to_le_bytes());
            for (at, byte) in entry.iter().enumerate() {
                bytes[4 + slot * 20 + at] = byte.rotate_left(5);
            }
        }
        MapMarkerTable::parse(&bytes).unwrap()
    }

    #[test]
    fn a_portal_sheet_map_is_nearly_opaque() {
        let mut texels = vec![0, 0, 0, 119, 110, 90, 60, 136];
        let_scene_through(&mut texels);
        assert_eq!(
            (texels[3], texels[7]),
            (PORTAL_SHEET_ALPHA, PORTAL_SHEET_ALPHA)
        );
    }

    #[test]
    fn a_portal_sheet_marks_every_portal_of_the_map() {
        let table = marker_table(&[(10, 601, 288), (10, 602, 288), (10, 610, 289), (0, 4, 288)]);
        let portals = sheet_portals(&table, 288, 0, &Default::default());
        assert_eq!(portals.len(), 2);
        assert!(portals.iter().all(|portal| portal.pulses));
        assert_eq!(portals[0].at, Vec2::new(10.0, -95.0));
        let mut masks = kuluu_snapshot::MapMarkerMasks::default();
        masks.words[14] = 1;
        let portals = sheet_portals(&table, 288, 0, &masks);
        assert!(portals.iter().all(|portal| !portal.pulses));
        assert_eq!(category_label(ESCHAN_PORTAL), "Eschan Portal");
    }

    #[test]
    fn the_sheet_ticks_are_registered_home_points_then_beginner_markers() {
        let table = marker_table(&[(0, 4, 231), (0, 5, 231), (4, 578, 231), (4, 9, 230)]);
        let mut masks = kuluu_snapshot::MapMarkerMasks::default();
        masks.words[0] = 1 << 4;
        let ticks = sheet_ticks(&table, 231, 0, &masks, false);
        assert_eq!(ticks.len(), 2);
        assert_eq!(ticks[0].color, TICK_BLUE);
        assert_eq!(ticks[1].color, TICK_YELLOW_GREEN);
        assert_eq!(ticks[1].at, Vec2::new(10.0, -95.0));
        // A Beginner marker needs no registration bit.
        let ticks = sheet_ticks(&table, 231, 0, &Default::default(), false);
        assert_eq!(ticks.len(), 1);
        assert_eq!(ticks[0].color, TICK_YELLOW_GREEN);
    }

    #[test]
    fn a_home_point_sheet_draws_every_home_point_and_pulses_the_unregistered() {
        let table = marker_table(&[(0, 4, 231), (0, 97, 231)]);
        let mut masks = kuluu_snapshot::MapMarkerMasks::default();
        masks.words[3] = 1 << 1;
        let pulses = |masks: &kuluu_snapshot::MapMarkerMasks| {
            sheet_ticks(&table, 231, 0, masks, true)
                .iter()
                .map(|tick| tick.pulses)
                .collect::<Vec<_>>()
        };
        assert_eq!(pulses(&Default::default()), [true, true]);
        assert_eq!(pulses(&masks), [true, false]);
        // A Survival Guide sheet keeps the registered Home Points only.
        assert_eq!(sheet_ticks(&table, 231, 0, &masks, false).len(), 1);
    }

    #[test]
    fn the_pulse_rises_fast_and_falls_slowly() {
        let at = |secs: f32| pulse_alpha(f64::from(secs));
        assert!((at(0.0) - PULSE_FLOOR).abs() < 1e-4);
        assert!((at(PULSE_RISE_SECS) - 1.0).abs() < 1e-4);
        assert!((at(PULSE_PERIOD_SECS - 1e-4) - PULSE_FLOOR).abs() < 1e-3);
        assert!((at(PULSE_PERIOD_SECS + PULSE_RISE_SECS) - 1.0).abs() < 1e-4);
        let half = PULSE_FLOOR + (1.0 - PULSE_FLOOR) / 2.0;
        assert!((at(PULSE_RISE_SECS / 2.0) - half).abs() < 1e-4);
        let fall_mid = (PULSE_PERIOD_SECS + PULSE_RISE_SECS) / 2.0;
        assert!((at(fall_mid) - half).abs() < 1e-4);
    }

    #[test]
    fn an_up_marker_is_a_teal_tick_after_the_beginner_marker() {
        let table = marker_table(&[(7, 287, 26), (4, 562, 26), (7, 1, 27)]);
        let ticks = sheet_ticks(&table, 26, 0, &Default::default(), false);
        let colors: Vec<_> = ticks.iter().map(|tick| tick.color).collect();
        assert_eq!(colors, [TICK_YELLOW_GREEN, TICK_TEAL]);
    }

    #[test]
    fn down_markers_are_teal_and_atmos_markers_tan_both_without_a_registration_bit() {
        let table = marker_table(&[(8, 375, 141), (7, 376, 141), (6, 470, 103), (8, 1, 103)]);
        let colors = |zone| {
            sheet_ticks(&table, zone, 0, &Default::default(), false)
                .iter()
                .map(|tick| tick.color)
                .collect::<Vec<_>>()
        };
        assert_eq!(colors(141), [TICK_TEAL, TICK_TEAL]);
        assert_eq!(colors(103), [TICK_TEAL, TICK_TAN]);
    }

    #[test]
    fn a_guide_is_labelled_and_anchored_apart_from_a_home_point() {
        assert_eq!(category_label(SURVIVAL_GUIDE_CATEGORY), "Survival Guide");
        assert_eq!(category_label(HOME_POINT_CATEGORY), "Home Point");
        assert_ne!(
            marker_anchor(SURVIVAL_GUIDE_CATEGORY),
            marker_anchor(HOME_POINT_CATEGORY)
        );
        let full = MinimapAabb {
            min: Vec2::new(-360.0, -340.0),
            max: Vec2::new(280.0, 300.0),
        };
        let focus = Vec2::new(-174.0, -80.0);
        let anchor = marker_anchor(SURVIVAL_GUIDE_CATEGORY);
        let window = preview_window(full, focus, anchor, 720.0 / 1280.0);
        assert!(((focus - window.min) / (window.max - window.min) - anchor).length() < 1e-5);
    }

    #[test]
    fn each_refused_request_is_one_notice_and_a_key_item_rechecks() {
        let mut preview = EventMapPreview::default();
        preview.marker = Some(EventMapMarker { category: 0, id: 3 });
        preview.resolved = preview.marker;
        preview.refuse(235, Some(402));
        let first = preview.denied().unwrap();
        assert_eq!(first.zone, 235);
        assert_eq!(first.reason, DenyReason::MissingKeyItem);
        preview.recheck(&[1]);
        assert_eq!(preview.resolved, preview.marker, "still refused");
        // Moving away and back is a new request.
        preview.refuse(235, Some(402));
        assert_ne!(preview.denied().unwrap().request, first.request);
        preview.recheck(&[402]);
        assert_eq!(preview.resolved, None, "owning the map reloads the row");
    }

    #[test]
    fn a_marker_without_a_place_is_refused_as_no_area_map() {
        let mut preview = EventMapPreview::default();
        preview.refuse(291, Some(2309));
        preview.refuse_no_area_map(291);
        let denied = preview.denied().unwrap();
        assert_eq!(denied.reason, DenyReason::NoAreaMap);
        preview.recheck(&[2309]);
        assert_eq!(preview.denied().unwrap().reason, DenyReason::NoAreaMap);
    }

    fn app_with_dialog(map_rows: Vec<Option<EventMapMarker>>, cursor: u32) -> App {
        let mut app = App::new();
        app.init_resource::<EventMapPreview>()
            .init_resource::<Time>()
            .add_systems(Update, follow_dialog_cursor);
        let mut scene = SceneState::default();
        scene.snapshot.dialog = Some(kuluu_snapshot::DialogState {
            map_rows,
            ..Default::default()
        });
        app.insert_resource(scene);
        app.insert_resource(InputMode::Dialog(DialogCursor {
            cursor,
            ..Default::default()
        }));
        app
    }

    #[test]
    fn the_preview_follows_the_cursor_row_and_ends_with_the_dialog() {
        let marker = EventMapMarker { category: 0, id: 3 };
        let mut app = app_with_dialog(vec![None, Some(marker)], 1);
        app.update();
        assert_eq!(
            app.world().resource::<EventMapPreview>().marker,
            Some(marker)
        );

        // A row without a marker shows no map.
        *app.world_mut().resource_mut::<InputMode>() = InputMode::Dialog(DialogCursor::default());
        app.update();
        assert_eq!(app.world().resource::<EventMapPreview>().marker, None);

        *app.world_mut().resource_mut::<InputMode>() = InputMode::Dialog(DialogCursor {
            cursor: 1,
            ..Default::default()
        });
        app.update();
        assert!(app.world().resource::<EventMapPreview>().marker.is_some());
        app.world_mut().resource_mut::<SceneState>().snapshot.dialog = None;
        app.update();
        assert_eq!(app.world().resource::<EventMapPreview>().marker, None);
    }

    #[test]
    fn a_shown_sheet_fades_out_when_the_event_closes() {
        let marker = EventMapMarker { category: 0, id: 3 };
        let mut app = app_with_dialog(vec![Some(marker)], 0);
        app.update();
        app.world_mut().resource_mut::<EventMapPreview>().shown = Some(ShownMap {
            map: (230, 0),
            image: Handle::default(),
            full: MinimapAabb {
                min: Vec2::ZERO,
                max: Vec2::ONE,
            },
            focus: Vec2::ZERO,
            anchor: MARKER_ANCHOR,
            label: "",
            area: None,
            others: Vec::new(),
            pulses: false,
            watermark: false,
            shade: HOME_POINT_SHEET_SHADE,
            portals: Vec::new(),
        });
        app.world_mut().resource_mut::<SceneState>().snapshot.dialog = None;
        let step = |app: &mut App, secs: f32| {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_secs_f32(secs));
            app.update();
        };
        step(&mut app, 0.0);
        step(&mut app, FADE_OUT_SECS / 2.0);
        let preview = app.world().resource::<EventMapPreview>();
        assert_eq!(preview.marker(), Some(marker));
        assert!((preview.opacity() - 0.5).abs() < 1e-3);

        step(&mut app, FADE_OUT_SECS);
        let preview = app.world().resource::<EventMapPreview>();
        assert_eq!(preview.marker(), None);
        assert_eq!(preview.opacity(), 1.0);
    }
}
