//! Teleport-point markers on the Full Map: the 0xF6xx records of the zone
//! marker table.
//!
//! The reference lists the records of the shown zone and map and draws an icon
//! for each observed category. The icons appear a moment after the open and
//! rise from clear to opaque. A registered icon then holds; an unregistered one
//! keeps falling to clear and rising again, on one clock from the open. The art
//! does not change with registration. The first reply after the open decides it;
//! later masks leave the drawn icons alone
//! (docs/map-teleport-marker-pulse-paired-observations-implement-b978-w36-20261222.json).
//! The icons are Kuluu's own shapes.

use std::path::PathBuf;

use bevy::prelude::*;
use bevy::ui::UiTransform;
use ffxi_dat::map_marker::{MapMarker, MapMarkerTable, MAP_MARKER_FILE_ID};
use kuluu_snapshot::MapMarkerMasks;

use kuluu_render_core::components::InGameEntity;
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_ui::input_mode::InputMode;

use crate::hud::event_map_preview::{
    BEGINNER_CATEGORY, DOWN_CATEGORY, TICK_TEAL, TICK_YELLOW_GREEN, UP_CATEGORY,
};
use crate::hud::map_screen::{map_open, MapScreenOverlayLayer, MapScreenState, MapView};
use crate::hud::style::pt;
use crate::minimap::retail::{CurrentMapCell, MapCalibration, MapOwnership, MinimapDatRoot};

pub(crate) const ICON_BOX: f32 = 12.0;
/// From the open to the first trace of the icons.
const APPEAR_SECS: f32 = 0.5;
/// The climb from clear to opaque.
const RISE_SECS: f32 = 0.37;
/// One fall and rise of an unregistered icon.
const PULSE_SECS: f32 = 1.85;
/// The UI blends in linear light and the reference in gamma space. Raising an
/// alpha to this power makes a part-faded icon read as strongly as there.
pub(crate) const BLEND_GAMMA: f32 = 2.2;

const BLUE: Color = Color::srgb_u8(62, 156, 224);
const DEEP_BLUE: Color = Color::srgb_u8(34, 84, 150);
const PALE_BLUE: Color = Color::srgb_u8(176, 208, 232);
const GREY: Color = Color::srgb_u8(176, 176, 172);
const DARK: Color = Color::srgb_u8(28, 30, 40);
const PAGE: Color = Color::srgb_u8(232, 222, 196);
const CLEAR: Color = Color::NONE;
/// The upper half of a Beginner leaf, as the reference draws it near (226, 214, 15).
const LEAF_YELLOW: Color = Color::srgb_u8(226, 214, 15);

const HOME_POINT: u16 = 0;
const TELEPOINT: u16 = 1;
const SURVIVAL_GUIDE: u16 = 2;
const WAYPOINT: u16 = 3;
const ZONE_CHANGE: u16 = 5;
const ATMOS: u16 = 6;
const ATMOS_S: u16 = 9;
pub(crate) const ESCHAN_PORTAL: u16 = 10;
const ETHEREAL_INGRESS: u16 = 11;

/// One rectangle of an icon, in points inside its [`ICON_BOX`].
#[derive(Debug, Clone, Copy)]
struct Part {
    left: f32,
    top: f32,
    width: f32,
    height: f32,
    /// Corner radius as a share of the box; 0 is square, 50 is round.
    radius: f32,
    turn: f32,
    fill: Color,
    edge: Color,
    edge_width: f32,
}

const fn part(left: f32, top: f32, width: f32, height: f32, fill: Color) -> Part {
    Part {
        left,
        top,
        width,
        height,
        radius: 0.0,
        turn: 0.0,
        fill,
        edge: CLEAR,
        edge_width: 0.0,
    }
}

impl Part {
    const fn round(mut self, radius: f32) -> Self {
        self.radius = radius;
        self
    }

    const fn turned(mut self, turn: f32) -> Self {
        self.turn = turn;
        self
    }

    const fn edged(mut self, edge: Color, width: f32) -> Self {
        self.edge = edge;
        self.edge_width = width;
        self
    }
}

/// A crystal: a tall hexagon-like pill with a lighter core.
const fn crystal(body: Color, core: Color) -> [Part; 2] {
    [
        part(3.0, 0.0, 6.0, 12.0, body).round(50.0).edged(DARK, 1.0),
        part(5.0, 2.0, 2.0, 8.0, core).round(50.0),
    ]
}

const HOME_POINT_ICON: [Part; 2] = crystal(BLUE, PALE_BLUE);
const TELEPOINT_ICON: [Part; 2] = crystal(PALE_BLUE, PAGE);
const SURVIVAL_GUIDE_ICON: [Part; 3] = [
    part(0.0, 3.0, 6.0, 7.0, PAGE).edged(DARK, 1.0),
    part(6.0, 3.0, 6.0, 7.0, PAGE).edged(DARK, 1.0),
    part(5.5, 3.0, 1.0, 8.0, DARK),
];
const WAYPOINT_ICON: [Part; 2] = [
    part(2.0, 2.0, 8.0, 8.0, BLUE)
        .turned(std::f32::consts::FRAC_PI_4)
        .edged(DARK, 1.0),
    part(4.5, 4.5, 3.0, 3.0, PALE_BLUE).round(50.0),
];
const ATMOS_ICON: [Part; 2] = [
    part(3.0, 0.0, 6.0, 5.0, GREY).edged(DARK, 1.0),
    part(1.5, 4.0, 9.0, 8.0, GREY).round(35.0).edged(DARK, 1.0),
];
const ESCHAN_ICON: [Part; 2] = [
    part(1.5, 1.5, 9.0, 9.0, DEEP_BLUE)
        .round(50.0)
        .edged(BLUE, 2.0),
    part(5.0, 0.0, 2.0, 12.0, PALE_BLUE).round(50.0),
];
const ETHEREAL_ICON: [Part; 2] = [
    part(1.0, 1.0, 10.0, 10.0, CLEAR)
        .round(50.0)
        .edged(DEEP_BLUE, 2.5),
    part(4.0, 4.0, 4.0, 4.0, BLUE).round(50.0),
];

/// A leaf, tip up: yellow above, the shared tick green below, on a short stem.
const BEGINNER_ICON: [Part; 4] = [
    part(4.0, 1.0, 4.0, 4.0, LEAF_YELLOW).turned(std::f32::consts::FRAC_PI_4),
    part(3.0, 2.5, 6.0, 8.0, LEAF_YELLOW).round(50.0),
    part(3.5, 6.5, 5.0, 4.0, TICK_YELLOW_GREEN).round(50.0),
    part(5.5, 9.5, 1.0, 2.5, TICK_YELLOW_GREEN),
];

/// A ring broken into four arcs round a dot.
const ZONE_CHANGE_ICON: [Part; 5] = [
    part(3.0, 0.5, 6.0, 2.0, BLUE).round(50.0),
    part(3.0, 9.5, 6.0, 2.0, BLUE).round(50.0),
    part(0.5, 3.0, 2.0, 6.0, BLUE).round(50.0),
    part(9.5, 3.0, 2.0, 6.0, BLUE).round(50.0),
    part(4.5, 4.5, 3.0, 3.0, BLUE).round(50.0),
];
/// An arrow with a stepped head over its shaft, pointing up.
const UP_ICON: [Part; 4] = [
    part(5.5, 0.5, 1.0, 1.5, TICK_TEAL),
    part(4.5, 2.0, 3.0, 1.5, TICK_TEAL),
    part(3.5, 3.5, 5.0, 1.5, TICK_TEAL),
    part(5.0, 5.0, 2.0, 6.5, TICK_TEAL),
];
/// [`UP_ICON`] turned over.
const DOWN_ICON: [Part; 4] = [
    part(5.5, 10.0, 1.0, 1.5, TICK_TEAL),
    part(4.5, 8.5, 3.0, 1.5, TICK_TEAL),
    part(3.5, 7.0, 5.0, 1.5, TICK_TEAL),
    part(5.0, 0.5, 2.0, 6.5, TICK_TEAL),
];

/// The icon of a category; `None` for a category the reference was not seen to
/// draw on the Full Map.
fn icon(category: u16) -> Option<&'static [Part]> {
    match category {
        HOME_POINT => Some(&HOME_POINT_ICON),
        TELEPOINT => Some(&TELEPOINT_ICON),
        SURVIVAL_GUIDE => Some(&SURVIVAL_GUIDE_ICON),
        WAYPOINT => Some(&WAYPOINT_ICON),
        BEGINNER_CATEGORY => Some(&BEGINNER_ICON),
        ZONE_CHANGE => Some(&ZONE_CHANGE_ICON),
        UP_CATEGORY => Some(&UP_ICON),
        DOWN_CATEGORY => Some(&DOWN_ICON),
        ATMOS | ATMOS_S => Some(&ATMOS_ICON),
        ESCHAN_PORTAL => Some(&ESCHAN_ICON),
        ETHEREAL_INGRESS => Some(&ETHEREAL_ICON),
        _ => None,
    }
}

/// One part of an Eschan Portal icon: its node, its colours at full strength,
/// and its turn. The event map preview draws the same icon.
pub(crate) fn eschan_parts() -> impl Iterator<Item = (Node, Color, Color, UiTransform)> {
    ESCHAN_ICON.iter().map(part_bundle)
}

fn part_bundle(shape: &Part) -> (Node, Color, Color, UiTransform) {
    let node = Node {
        position_type: PositionType::Absolute,
        left: pt(shape.left),
        top: pt(shape.top),
        width: pt(shape.width),
        height: pt(shape.height),
        border: UiRect::all(pt(shape.edge_width)),
        border_radius: BorderRadius::all(Val::Percent(shape.radius)),
        ..default()
    };
    let turn = UiTransform::from_rotation(Rot2::radians(shape.turn));
    (node, shape.fill, shape.edge, turn)
}

/// Whether the marker is registered. Until the reply arrives the masks read as
/// all clear, so only the categories without a bitset are.
fn is_registered(marker: &MapMarker, masks: Option<&MapMarkerMasks>) -> bool {
    masks
        .copied()
        .unwrap_or_default()
        .registered(marker.category, u16::from(marker.registration_bit))
}

/// The registration masks of one open map. The scene can still hold the masks of
/// an earlier open, so the reply is the first change after the open. A reply equal
/// to those is no change, so the masks also settle once the icons appear.
#[derive(Debug, Default, Clone, Copy)]
struct HeldMasks {
    at_open: Option<MapMarkerMasks>,
    held: Option<MapMarkerMasks>,
}

impl HeldMasks {
    fn opened(live: Option<MapMarkerMasks>) -> Self {
        Self {
            at_open: live,
            held: None,
        }
    }

    /// `since` is the time from the open in seconds.
    fn observe(&mut self, live: Option<MapMarkerMasks>, since: f32) {
        if live.is_none() {
            *self = Self::default();
        } else if self.held.is_none() && (live != self.at_open || since >= APPEAR_SECS) {
            self.held = live;
        }
    }

    fn current(&self) -> Option<&MapMarkerMasks> {
        self.held.as_ref().or(self.at_open.as_ref())
    }
}

/// The icon alpha `since` seconds after the open.
fn icon_alpha(since: f32, registered: bool) -> f32 {
    let shown = since - APPEAR_SECS;
    if shown < RISE_SECS {
        return (shown / RISE_SECS).max(0.0);
    }
    if registered {
        return 1.0;
    }
    let fall = PULSE_SECS - RISE_SECS;
    let phase = (shown - RISE_SECS) % PULSE_SECS;
    if phase < fall {
        1.0 - phase / fall
    } else {
        (phase - fall) / RISE_SECS
    }
}

/// The marker's Bevy world position; the game's Z axis points the other way.
fn world(marker: &MapMarker) -> Vec3 {
    Vec3::new(marker.position[0], 0.0, -marker.position[1])
}

pub struct MapTeleportMarkerPlugin;

impl Plugin for MapTeleportMarkerPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<TeleportMarkers>().add_systems(
            Update,
            (list_teleport_markers, draw_teleport_markers)
                .chain()
                .after(crate::hud::map_screen::reset_map_screen_on_open),
        );
    }
}

/// The records of the map now shown.
#[derive(Resource, Default)]
struct TeleportMarkers {
    table: Option<(PathBuf, MapMarkerTable)>,
    /// The zone and sub map the list was built for.
    map: Option<(u16, u8)>,
    shown: Vec<MapMarker>,
    opened_at: f32,
    masks: HeldMasks,
}

fn list_teleport_markers(
    mode: Res<InputMode>,
    state: Res<MapScreenState>,
    scene: Res<SceneState>,
    cell: Option<Res<CurrentMapCell>>,
    ownership: Option<Res<MapOwnership>>,
    dat_root: Option<Res<MinimapDatRoot>>,
    calib: Option<ResMut<MapCalibration>>,
    time: Res<Time>,
    mut markers: ResMut<TeleportMarkers>,
    mut was_open: Local<bool>,
) {
    let open = map_open(&mode);
    let live_masks = scene.snapshot.map_marker_masks;
    if open && !*was_open {
        markers.opened_at = time.elapsed_secs();
        markers.masks = HeldMasks::opened(live_masks);
    }
    if open {
        let since = time.elapsed_secs() - markers.opened_at;
        markers.masks.observe(live_masks, since);
    }
    *was_open = open;
    let root = dat_root.as_ref().and_then(|d| d.0.as_ref());
    let live_zone = scene.snapshot.zone_id.unwrap_or(0);
    let viewed = state.viewed_override(live_zone);
    // A live map the player does not own draws the NO MAP stamp alone.
    let no_map = viewed.is_none() && ownership.is_some_and(|o| o.no_map) && !state.event_view;
    let map = match (open && !state.route_chart && !no_map, root, viewed) {
        (false, ..) | (_, None, _) => None,
        (_, Some(root), Some((zone, index))) => calib
            .and_then(|mut c| c.ensure_dll(root.root()))
            .and_then(|dll| dll.zone_maps(zone).get(usize::from(index)).copied())
            .map(|record| (zone, record.sub_zone_id)),
        (_, Some(_), None) => Some((
            live_zone,
            cell.as_ref()
                .and_then(|c| c.record)
                .map_or(0, |record| record.sub_zone_id),
        )),
    };
    if map == markers.map {
        return;
    }
    markers.map = map;
    markers.shown.clear();
    let (Some((zone, sub_map)), Some(root)) = (map, root) else {
        return;
    };
    if markers
        .table
        .as_ref()
        .is_none_or(|(path, _)| path != root.root())
    {
        markers.table = root
            .resolve(MAP_MARKER_FILE_ID)
            .ok()
            .map(|location| location.path_under(root))
            .and_then(|path| std::fs::read(path).ok())
            .and_then(|bytes| MapMarkerTable::parse(&bytes))
            .map(|table| (root.root().to_path_buf(), table));
    }
    let shown = markers.table.as_ref().map(|(_, table)| {
        table
            .in_map(zone, sub_map)
            .filter(|m| icon(m.category).is_some())
            .copied()
            .collect()
    });
    markers.shown = shown.unwrap_or_default();
}

#[derive(Component)]
struct TeleportIcon {
    index: usize,
    map: (u16, u8),
}

#[derive(Component)]
struct TeleportPart {
    index: usize,
    fill: Color,
    edge: Color,
}

fn faded(color: Color, alpha: f32) -> Color {
    color.with_alpha(color.alpha() * alpha)
}

fn draw_teleport_markers(
    view: Res<MapView>,
    markers: Res<TeleportMarkers>,
    time: Res<Time>,
    layer: Query<Entity, With<MapScreenOverlayLayer>>,
    mut icons: Query<(Entity, &TeleportIcon, &mut Node)>,
    mut parts: Query<(&TeleportPart, &mut BackgroundColor, &mut BorderColor)>,
    mut commands: Commands,
) {
    let at = |marker: &MapMarker| view.visible_aabb?.world_to_uv_or_offscreen(world(marker));
    let since = time.elapsed_secs() - markers.opened_at;
    let look = |index: usize| {
        markers
            .shown
            .get(index)
            .map_or(0.0, |m| {
                icon_alpha(since, is_registered(m, markers.masks.current()))
            })
            .powf(BLEND_GAMMA)
    };
    let mut present = vec![false; markers.shown.len()];
    for (entity, drawn, mut node) in &mut icons {
        let current = (markers.map == Some(drawn.map))
            .then(|| markers.shown.get(drawn.index))
            .flatten();
        match current {
            Some(marker) => {
                present[drawn.index] = true;
                match at(marker) {
                    Some(uv) => {
                        let (left, top) = (Val::Percent(uv.x * 100.0), Val::Percent(uv.y * 100.0));
                        if node.left != left || node.top != top || node.display != Display::Flex {
                            node.left = left;
                            node.top = top;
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
            None => commands.entity(entity).despawn(),
        }
    }
    for (part, mut fill, mut edge) in &mut parts {
        let alpha = look(part.index);
        let (want_fill, want_edge) = (
            faded(part.fill, alpha),
            BorderColor::all(faded(part.edge, alpha)),
        );
        if fill.0 != want_fill {
            fill.0 = want_fill;
        }
        if *edge != want_edge {
            *edge = want_edge;
        }
    }
    let (Ok(layer), Some(map)) = (layer.single(), markers.map) else {
        return;
    };
    for (index, marker) in markers.shown.iter().enumerate() {
        if present[index] {
            continue;
        }
        let (Some(uv), Some(shape)) = (at(marker), icon(marker.category)) else {
            continue;
        };
        commands
            .spawn((
                InGameEntity,
                TeleportIcon { index, map },
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Percent(uv.x * 100.0),
                    top: Val::Percent(uv.y * 100.0),
                    width: pt(ICON_BOX),
                    height: pt(ICON_BOX),
                    margin: UiRect {
                        left: pt(-ICON_BOX * 0.5),
                        top: pt(-ICON_BOX * 0.5),
                        ..default()
                    },
                    ..default()
                },
                // Under the player and member markers.
                ZIndex(-1),
                ChildOf(layer),
            ))
            .with_children(|icon| {
                for shape in shape {
                    let (node, fill, edge, turn) = part_bundle(shape);
                    icon.spawn((
                        TeleportPart { index, fill, edge },
                        node,
                        turn,
                        BackgroundColor(CLEAR),
                        BorderColor::all(CLEAR),
                    ));
                }
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::minimap::MinimapAabb;

    fn marker(category: u16, registration_bit: u8) -> MapMarker {
        MapMarker {
            id: 500,
            category,
            zone: 256,
            sub_map: 0,
            registration_bit,
            position: [10.0, 20.0],
        }
    }

    #[test]
    fn categories_with_a_bitset_read_their_bit() {
        let mut masks = MapMarkerMasks::default();
        masks.words[8] = 0x55;
        masks.words[12] = 1;
        assert!(is_registered(&marker(WAYPOINT, 2), Some(&masks)));
        assert!(!is_registered(&marker(WAYPOINT, 1), Some(&masks)));
        assert!(is_registered(&marker(TELEPOINT, 0), Some(&masks)));
        for category in [HOME_POINT, SURVIVAL_GUIDE, ATMOS_S, ESCHAN_PORTAL] {
            assert!(!is_registered(&marker(category, 0), None), "{category}");
        }
        for category in [ATMOS, ETHEREAL_INGRESS] {
            assert!(is_registered(&marker(category, 1), None), "{category}");
        }
    }

    fn masks_with(word: u32) -> Option<MapMarkerMasks> {
        let mut masks = MapMarkerMasks::default();
        masks.words[0] = word;
        Some(masks)
    }

    #[test]
    fn the_first_reply_after_the_open_decides_the_registration() {
        let mut masks = HeldMasks::opened(None);
        masks.observe(None, 0.0);
        assert_eq!(masks.current(), None);
        masks.observe(masks_with(0), 0.1);
        masks.observe(masks_with(1), 0.2);
        assert_eq!(masks.current(), masks_with(0).as_ref());
    }

    #[test]
    fn a_reopened_map_takes_the_new_reply_over_the_kept_masks() {
        let mut masks = HeldMasks::opened(masks_with(0));
        masks.observe(masks_with(0), 0.1);
        masks.observe(masks_with(1), 0.2);
        assert_eq!(masks.current(), masks_with(1).as_ref());

        let mut unchanged = HeldMasks::opened(masks_with(0));
        unchanged.observe(masks_with(0), APPEAR_SECS);
        unchanged.observe(masks_with(1), APPEAR_SECS + 0.1);
        assert_eq!(unchanged.current(), masks_with(0).as_ref());

        unchanged.observe(None, APPEAR_SECS + 0.2);
        assert_eq!(unchanged.current(), None, "a zone change drops them");
    }

    #[test]
    fn observed_categories_have_icons_and_the_rest_do_not() {
        for category in 0..=11 {
            assert!(icon(category).is_some(), "{category}");
        }
        assert!(icon(12).is_none());
    }

    /// The drawing system gives each listed zone-change, up and down marker an
    /// icon that holds with no registration reply.
    #[test]
    fn zone_change_up_and_down_markers_draw_and_hold() {
        let shown: Vec<MapMarker> = [ZONE_CHANGE, UP_CATEGORY, DOWN_CATEGORY]
            .map(|category| marker(category, 0))
            .to_vec();
        let mut app = App::new();
        app.insert_resource(MapView {
            visible_aabb: Some(MinimapAabb {
                min: Vec2::splat(-100.0),
                max: Vec2::splat(100.0),
            }),
            ..default()
        })
        .insert_resource(TeleportMarkers {
            map: Some((256, 0)),
            shown,
            ..default()
        })
        .init_resource::<Time>()
        .add_systems(Update, draw_teleport_markers);
        app.world_mut().spawn(MapScreenOverlayLayer);
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs_f32(APPEAR_SECS + PULSE_SECS));
        app.update();
        app.update();

        let world = app.world_mut();
        let mut parts = world.query::<(&TeleportPart, &BackgroundColor)>();
        let drawn: Vec<(usize, Color)> = parts
            .iter(world)
            .map(|(part, fill)| (part.index, fill.0))
            .collect();
        for (index, color, count) in [
            (0, BLUE, ZONE_CHANGE_ICON.len()),
            (1, TICK_TEAL, UP_ICON.len()),
            (2, TICK_TEAL, DOWN_ICON.len()),
        ] {
            let of: Vec<_> = drawn.iter().filter(|(at, _)| *at == index).collect();
            assert_eq!(of.len(), count, "{index}");
            assert!(of.iter().all(|(_, fill)| *fill == color), "{of:?}");
        }
    }

    #[test]
    fn a_beginner_marker_has_an_icon_and_needs_no_registration_mask() {
        assert!(icon(BEGINNER_CATEGORY).is_some());
        assert!(is_registered(&marker(BEGINNER_CATEGORY, 0), None));
    }

    #[test]
    fn icons_rise_then_registered_hold_and_unregistered_pulse() {
        let risen = APPEAR_SECS + RISE_SECS;
        let trough = APPEAR_SECS + PULSE_SECS;
        for registered in [true, false] {
            assert_eq!(icon_alpha(0.0, registered), 0.0);
            assert_eq!(icon_alpha(APPEAR_SECS, registered), 0.0);
            assert!((icon_alpha(APPEAR_SECS + RISE_SECS * 0.5, registered) - 0.5).abs() < 0.01);
        }
        for since in [risen, trough, trough + PULSE_SECS * 0.5] {
            assert_eq!(icon_alpha(since, true), 1.0);
        }
        assert!(icon_alpha(risen, false) > 0.99);
        assert!(icon_alpha(trough, false) < 0.01);
        assert!(icon_alpha(trough + RISE_SECS, false) > 0.99);
        assert!(icon_alpha(trough + PULSE_SECS, false) < 0.01);
    }
}
