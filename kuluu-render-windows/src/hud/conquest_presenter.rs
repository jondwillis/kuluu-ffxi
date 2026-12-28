//! The Conquest view: the scrolled map with its markers and free cursor,
//! the panel for the cursor's context, and the Conquest Points box.
//!
//! The observed reference view is recorded in
//! `docs/conquest-region-november-observations.json` under `kuluu_view`.
//! The map geography is game content. Markers, labels, the cursor and the
//! panels are Kuluu-drawn.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::text::{LetterSpacing, LineBreak};
use bevy::window::PrimaryWindow;
use ffxi_dat::conquest_regions::{ConquestMarker, LabelSide};

use kuluu_render_core::components::InGameEntity;
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_ui::input_mode::{InputMode, MenuKind};
use kuluu_render_ui::ui_element_atlas::UiElementDatRoot;
use kuluu_render_ui::ui_font::menu_text_width_px;

use super::conquest_cursor::{MapView, JEUNO_CITY, MAP_SIDE};
use super::conquest_map::{
    ConquestHelp, ConquestMapContent, ConquestMapLocations, ConquestPresentationReady,
    CONQUEST_PAGE,
};
use super::layout::{HudPlace, HudRegion};
use super::menu_navigation::{MenuNavigationSet, MenuRoute};
use super::region_maps::RegionInfoRequested;
use super::style::{map_backdrop_alpha, text_size, Length, REGION_SHEET_ALPHA};
use super::typography::{list_row_face, MenuLabelFace};
use super::{chrome, style};
use crate::hud::window_effect::WindowIdentity;
use kuluu_snapshot::{ConquestControl, ConquestPoints, ConquestWorld};

/// The three nations in response lane order, which is also city order.
const NATIONS: [(&str, ConquestControl); 3] = [
    ("San d'Oria", ConquestControl::SanDOria),
    ("Bastok", ConquestControl::Bastok),
    ("Windurst", ConquestControl::Windurst),
];

/// The influence byte that the reference showed as beastman dominance.
const INFLUENCE_BEASTMEN_DOMINANT: u8 = 0x40;
/// Each nation's influence tier, lowest first: how far its arrow turns
/// clockwise from pointing up, in degrees, and its word.
const INFLUENCE_TIERS: [(f32, &str); 4] = [
    (180.0, "Minimal"),
    (135.0, "Minor"),
    (45.0, "Major"),
    (0.0, "Dominant"),
];

const BADGE: Length = Length::points(12.0);
/// A crest marker; the reference draws it larger than a plain square.
const CREST: Length = Length::points(22.0);
/// The orb of a zone, or of a region with no controller: 14 px across in a
/// 720 line reference frame.
const ORB: Length = Length::points(14.0);
/// From a marker's edge to a label beside it.
const LABEL_GAP: Length = Length::points(3.0);
/// From a point's middle to the cursor's hand or a label with no marker.
const POINT_OFFSET: Length = Length::points(9.0);

/// How long the opening map shows the nation ranking alone, without markers,
/// cursor or help, before it selects the current region. The reference held it
/// between 0.96 and 1.36 s after `/regionmap`, twice.
/// Marker names take the upright list face. At this size "Western Adoulin" and
/// "Rala Waterways" come within 0.95 of the reference's widths.
const MARKER_LABEL_SIZE: Length = Length::points(14.0);

pub(super) const PANEL_TEXT_SIZE: Length = Length::points(11.0);
/// The letter spacing of panel text, in logical pixels. It holds "Coalition
/// Rank" and "Regional Control" near the reference's widths.
const PANEL_TRACKING_PX: f32 = 0.75;
/// The width inside a region page panel: the panel less its padding and its
/// one pixel rules.
pub(super) const PANEL_TEXT_ROOM: Length =
    Length::points(style::space::PANEL_WIDTH.pt() - 2.0 * style::space::GUTTER.pt() - 2.0);

const RANKING_INTRO_SECONDS: f32 = 1.2;

struct OpenMap {
    map: MapView,
    seconds: f32,
}

/// The open map's cursor and scroll. Empty while the map is closed.
#[derive(Resource, Default)]
struct ConquestView(Option<OpenMap>);

/// The receipt of the data a Region Info request left behind. The map draws none of that
/// data while the request waits (docs/charts/hud-region-info.md).
#[derive(Resource, Default)]
struct ConquestReplyAwaited(Option<u64>);

fn await_conquest_reply(
    mut requests: MessageReader<RegionInfoRequested>,
    scene: Option<Res<SceneState>>,
    mut awaited: ResMut<ConquestReplyAwaited>,
) {
    if requests.read().count() == 0 {
        return;
    }
    awaited.0 = scene
        .as_deref()
        .and_then(|scene| scene.snapshot.conquest_world.as_ref())
        .map(|world| world.receipt);
}

/// What the spawned surface shows. The surface respawns when it changes.
#[derive(Clone, PartialEq)]
struct SurfaceKey {
    world: Option<ConquestWorld>,
    points: Option<ConquestPoints>,
    image: Handle<Image>,
    selected: Option<ConquestMarker>,
    current: Option<ConquestMarker>,
    current_locality: bool,
    /// The opening ranking is still up.
    intro: bool,
}

#[derive(Component)]
struct Surface(SurfaceKey);

#[derive(Component)]
pub(super) struct MapNode;

#[derive(Component)]
pub(super) struct CursorNode;

pub struct ConquestPresentationPlugin;

impl Plugin for ConquestPresentationPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<super::menu_cell_art::SharedCursorArtPlugin>() {
            app.add_plugins(super::menu_cell_art::SharedCursorArtPlugin);
        }
        app.init_resource::<ConquestPresentationReady>()
            .init_resource::<ConquestHelp>()
            .init_resource::<ConquestView>()
            .init_resource::<ConquestReplyAwaited>()
            .add_message::<RegionInfoRequested>()
            .add_systems(
                Update,
                (await_conquest_reply, sync_surface)
                    .chain()
                    .after(MenuNavigationSet::Presentation)
                    .before(chrome::apply_panel_chrome),
            );
    }
}

/// The Conquest map is on top of the menu stack.
pub fn map_open(mode: &InputMode) -> bool {
    matches!(mode, InputMode::Menu(stack) if stack.current().is_some_and(|level|
        level.kind == MenuKind::Provided { route: MenuRoute::RegionInfo, page: CONQUEST_PAGE }))
}

/// The held cursor direction. The reference moves the cursor with the
/// numeric pad; the arrow keys are Kuluu's other menu direction keys.
pub(super) fn held_direction(keys: &ButtonInput<KeyCode>) -> Vec2 {
    let axis = |negative: [KeyCode; 2], positive: [KeyCode; 2]| {
        f32::from(i8::from(keys.any_pressed(positive)) - i8::from(keys.any_pressed(negative)))
    };
    Vec2::new(
        axis(
            [KeyCode::ArrowLeft, KeyCode::Numpad4],
            [KeyCode::ArrowRight, KeyCode::Numpad6],
        ),
        axis(
            [KeyCode::ArrowUp, KeyCode::Numpad8],
            [KeyCode::ArrowDown, KeyCode::Numpad2],
        ),
    )
}

fn control_of(marker: ConquestMarker, world: Option<&ConquestWorld>) -> Option<ConquestControl> {
    match marker {
        ConquestMarker::City(index) => NATIONS.get(index).map(|(_, control)| *control),
        ConquestMarker::Region(index) => world.and_then(|world| world.controls.get(index).copied()),
    }
}

fn nation_name(control: ConquestControl) -> Option<&'static str> {
    NATIONS
        .iter()
        .find_map(|(name, nation)| (*nation == control).then_some(*name))
}

/// The help line for the cursor's context. Only the observed sentences are
/// given; unrecognized control values have none. Jeuno is no nation's region
/// and names itself.
fn help_for(selected: Option<ConquestMarker>, world: Option<&ConquestWorld>) -> String {
    if selected == Some(ConquestMarker::City(JEUNO_CITY)) {
        return "This region is currently under the control of Jeuno.".into();
    }
    match selected.and_then(|marker| control_of(marker, world)) {
        Some(ConquestControl::Beastmen) => {
            "This region is under the control of the beastmen.".into()
        }
        Some(ConquestControl::Neutral) => "This region is not under any country's control.".into(),
        Some(control) => nation_name(control)
            .map(|name| format!("This region is currently under the control of {name}."))
            .unwrap_or_default(),
        None => String::new(),
    }
}

#[derive(Debug, Clone, PartialEq)]
enum PanelLine {
    Heading(String),
    Value(String),
    /// A sentence that wraps inside the panel's width, in the height of the
    /// three tier rows it stands for.
    Sentence(String),
    /// The days to the next tally, set at the right edge.
    Days(String),
    /// A side's influence bar in the current region, filled by its percent share.
    Bar(String, u8),
    /// A nation's influence tier in another region, as an index into
    /// [`INFLUENCE_TIERS`].
    Tier(usize),
}

/// The tiers of San d'Oria, Bastok and Windurst that an influence byte packs as
/// `san + 4 * bastok + 16 * windurst`. None for a byte that carries more.
/// Observed in `docs/conquest-influence-bell-idle-paired-implement-084c-w410-20261225.json`.
fn influence_tiers(byte: u8) -> Option<[usize; 3]> {
    (byte < 64).then(|| [byte, byte >> 2, byte >> 4].map(|tier| usize::from(tier & 3)))
}

/// The bar with the largest share, the first of equal ones. The reference
/// highlights it (docs/conquest-influence-bell-idle-paired-implement-084c-w410-20261225.json,
/// `zdd_23_9_conquest.states`). None while every share is zero.
fn leading_share(shares: &[u8; 4]) -> Option<usize> {
    let most = *shares.iter().max()?;
    (most > 0).then(|| shares.iter().position(|share| *share == most))?
}

/// The context panel's lines: the nation ranking away from every marker,
/// and regional control on a region. A city has no panel.
fn panel_lines(
    selected: Option<ConquestMarker>,
    world: Option<&ConquestWorld>,
    in_selected_region: bool,
) -> Vec<PanelLine> {
    use PanelLine::{Bar, Days, Heading, Tier, Value};
    let Some(world) = world else {
        return Vec::new();
    };
    match selected {
        None => {
            if world.ranks.iter().any(|rank| !(1..=3).contains(rank)) {
                return Vec::new();
            }
            let mut lanes: Vec<_> = NATIONS.iter().zip(world.ranks).collect();
            lanes.sort_by_key(|(_, rank)| *rank);
            std::iter::once(Heading("Balance of Power".into()))
                .chain(
                    lanes
                        .into_iter()
                        .map(|((name, _), rank)| Value(format!("{rank}. {name}"))),
                )
                .collect()
        }
        Some(ConquestMarker::City(_)) => Vec::new(),
        Some(ConquestMarker::Region(index)) => {
            let mut lines = vec![Heading("Regional Control".into())];
            match world.controls.get(index) {
                Some(ConquestControl::Beastmen) => lines.push(Value("Beastmen".into())),
                Some(ConquestControl::Neutral) => lines.push(Value("Neutral".into())),
                Some(control) => lines.extend(nation_name(*control).map(|name| Value(name.into()))),
                None => {}
            }
            lines.push(Heading("Next tally in".into()));
            lines.push(Days(format!("{} days.", world.tally_days)));
            lines.push(Heading("Regional Influence".into()));
            if in_selected_region {
                let sides = NATIONS.iter().map(|(name, _)| *name).chain(["Beastmen"]);
                lines.extend(
                    sides
                        .zip(world.current_shares)
                        .map(|(name, share)| Bar(name.into(), share)),
                );
            } else {
                match world.influence.get(index) {
                    Some(&INFLUENCE_BEASTMEN_DOMINANT) => {
                        lines.push(PanelLine::Sentence("The beastmen are dominant.".into()));
                    }
                    Some(&byte) => {
                        if let Some(tiers) = influence_tiers(byte) {
                            for ((name, _), tier) in NATIONS.iter().zip(tiers) {
                                lines.push(Value((*name).into()));
                                lines.push(Tier(tier));
                            }
                        }
                    }
                    None => {}
                }
            }
            lines
        }
    }
}

/// The install content and the frame's context for the map.
#[derive(SystemParam)]
struct MapSources<'w, 's> {
    mode: Option<Res<'w, InputMode>>,
    scene: Option<Res<'w, SceneState>>,
    source: Option<Res<'w, UiElementDatRoot>>,
    content: Option<ResMut<'w, ConquestMapContent>>,
    images: Option<ResMut<'w, Assets<Image>>>,
    windows: Query<'w, 's, &'static Window, With<PrimaryWindow>>,
    time: Option<Res<'w, Time>>,
    keys: Option<Res<'w, ButtonInput<KeyCode>>>,
    awaited: Res<'w, ConquestReplyAwaited>,
}

/// What the presenter publishes and keeps between frames.
#[derive(SystemParam)]
struct MapOutputs<'w> {
    ready: ResMut<'w, ConquestPresentationReady>,
    help: ResMut<'w, ConquestHelp>,
    view: ResMut<'w, ConquestView>,
}

type MapNodes<'w, 's> = Query<'w, 's, &'static mut Node, (With<MapNode>, Without<CursorNode>)>;
type CursorNodes<'w, 's> = Query<'w, 's, &'static mut Node, (With<CursorNode>, Without<MapNode>)>;

fn sync_surface(
    mut commands: Commands,
    sources: MapSources,
    outputs: MapOutputs,
    surfaces: Query<(Entity, &Surface)>,
    mut maps: MapNodes,
    mut cursors: CursorNodes,
) {
    let MapSources {
        mode,
        scene,
        source,
        content,
        images,
        windows,
        time,
        keys,
        awaited,
    } = sources;
    let MapOutputs {
        mut ready,
        mut help,
        mut view,
    } = outputs;
    let root = source.as_ref().and_then(|source| source.0.clone());
    let loaded = content
        .zip(root)
        .zip(images)
        .and_then(|((mut content, root), mut images)| {
            let image = match content.attempted_image(Some(&root)) {
                Some(image) => image,
                None => content.image(Some(&root), &mut images),
            }?;
            Some((image, content.locations(Some(&root))?.clone()))
        });
    ready.set_if_neq(ConquestPresentationReady(loaded.is_some()));
    let aspect = windows
        .single()
        .ok()
        .filter(|window| window.height() > 0.0)
        .map(|window| window.width() / window.height());
    let open = mode.is_some_and(|mode| map_open(&mode));
    let (Some((image, locations)), Some(aspect), Some(scene), true) = (loaded, aspect, scene, open)
    else {
        view.0 = None;
        help.set_if_neq(ConquestHelp::default());
        for (entity, _) in &surfaces {
            commands.entity(entity).despawn();
        }
        return;
    };
    let snapshot = &scene.snapshot;
    let open_map = view.0.get_or_insert_with(|| OpenMap {
        map: MapView::open(&locations, snapshot.zone_id, aspect),
        seconds: 0.0,
    });
    let direction = keys.as_deref().map_or(Vec2::ZERO, held_direction);
    let seconds = time.as_deref().map_or(0.0, Time::delta_secs);
    open_map.seconds += seconds;
    let intro = open_map.seconds < RANKING_INTRO_SECONDS;
    let map_view = &mut open_map.map;
    map_view.advance(&locations, direction, seconds, aspect);

    let world = snapshot
        .conquest_world
        .as_ref()
        .filter(|world| Some(world.receipt) != awaited.0);
    let selected = map_view.cursor.unique_candidate().filter(|_| !intro);
    help.set_if_neq(ConquestHelp(help_for(selected, world)));
    let key = SurfaceKey {
        world: world.cloned(),
        points: snapshot
            .conquest_points
            .clone()
            .filter(|points| Some(points.receipt) != awaited.0),
        image,
        selected,
        current: snapshot
            .zone_id
            .and_then(|zone| locations.marker_for_zone(zone)),
        current_locality: snapshot
            .zone_id
            .is_some_and(|zone| locations.localities.iter().any(|entry| entry.zone == zone)),
        intro,
    };
    if surfaces.iter().all(|(_, surface)| surface.0 == key) && !surfaces.is_empty() {
        for mut node in &mut maps {
            place_map(&mut node, map_view);
        }
        for mut node in &mut cursors {
            place_anchor(&mut node, map_view.cursor.position);
        }
        return;
    }
    for (entity, _) in &surfaces {
        commands.entity(entity).despawn();
    }
    spawn_map(&mut commands, &locations, &key, map_view);
    spawn_points(&mut commands, &key);
    spawn_panel(&mut commands, &key);
}

pub(super) fn place_map(node: &mut Node, view: &MapView) {
    let (left, top) = (
        Val::Vh(view.origin.x * 100.0),
        Val::Vh(view.origin.y * 100.0),
    );
    if (node.left, node.top) != (left, top) {
        node.left = left;
        node.top = top;
    }
}

pub(super) fn place_anchor(node: &mut Node, position: Vec2) {
    let (left, top) = (
        Val::Percent(position.x * 100.0),
        Val::Percent(position.y * 100.0),
    );
    if (node.left, node.top) != (left, top) {
        node.left = left;
        node.top = top;
    }
}

/// A point on the map. Its children are centred on the point.
pub(super) fn anchor(position: Vec2) -> Node {
    let mut node = Node {
        position_type: PositionType::Absolute,
        width: Val::ZERO,
        height: Val::ZERO,
        justify_content: JustifyContent::Center,
        align_items: AlignItems::Center,
        ..default()
    };
    place_anchor(&mut node, position);
    node
}

/// A zero-size box at its anchor's point whose one child hangs off `side`.
pub(super) fn side_box(side: LabelSide) -> Node {
    let (flex_direction, justify_content) = match side {
        LabelSide::Above => (FlexDirection::Column, JustifyContent::FlexEnd),
        LabelSide::Below => (FlexDirection::Column, JustifyContent::FlexStart),
        LabelSide::Left => (FlexDirection::Row, JustifyContent::FlexEnd),
        LabelSide::Right => (FlexDirection::Row, JustifyContent::FlexStart),
    };
    Node {
        position_type: PositionType::Absolute,
        left: Val::ZERO,
        top: Val::ZERO,
        width: Val::ZERO,
        height: Val::ZERO,
        flex_direction,
        justify_content,
        align_items: AlignItems::Center,
        ..default()
    }
}

/// The margin that holds a `side_box` child clear of a bare point.
pub(super) fn side_margin(side: LabelSide) -> UiRect {
    side_margin_of(side, POINT_OFFSET)
}

/// The margin that holds a label clear of a marker of `size`. A label above or
/// below needs no gap: its line height leaves one.
fn label_margin(side: LabelSide, size: Length) -> UiRect {
    if size == Length::points(0.0) {
        return side_margin(side);
    }
    let edge = size.times(0.5);
    side_margin_of(
        side,
        match side {
            LabelSide::Above | LabelSide::Below => edge,
            LabelSide::Left | LabelSide::Right => edge.plus(LABEL_GAP),
        },
    )
}

fn side_margin_of(side: LabelSide, offset: Length) -> UiRect {
    let offset = offset.val();
    match side {
        LabelSide::Above => UiRect::bottom(offset),
        LabelSide::Below => UiRect::top(offset),
        LabelSide::Left => UiRect::right(offset),
        LabelSide::Right => UiRect::left(offset),
    }
}

/// Red, blue and yellow for the three nations, as on the reference's
/// emblems. The blue is the red token turned to blue.
fn control_color(control: Option<ConquestControl>) -> Color {
    match control {
        Some(ConquestControl::SanDOria) => style::theme::DANGER,
        Some(ConquestControl::Bastok) => style::theme::DANGER.rotate_hue(225.0),
        Some(ConquestControl::Windurst) => style::theme::WARN,
        Some(ConquestControl::Beastmen) => style::theme::FAINT.darker(0.15),
        Some(ConquestControl::Neutral) => style::theme::MUTED,
        Some(ConquestControl::Unknown(_)) | None => style::theme::FAINT.with_alpha(0.35),
    }
}

pub(super) struct MarkerStyle {
    pub size: Length,
    pub round: bool,
    pub color: Color,
    pub label: Color,
    pub crest: Option<Crest>,
}

/// The emblem a nation or city marker carries. The shapes are Kuluu's own
/// vector art, matched to the reference's colour and shape class: a winged
/// figure on red, a ring on the beastmen's square (red on grey-blue where
/// they hold a Conquest region, dark on pale elsewhere), an inverted wedge on
/// Jeuno's white one, a blue disc on Bastok's white frame, a green tree on
/// Windurst's yellow one, a gold-headed silver shield between two wings on Adoulin's blue and grey
/// horns over a ring on the Empire's black, orange-rimmed square.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Crest {
    Nation(ConquestControl),
    /// The beastmen as holders on the Conquest map. The Besieged and Campaign
    /// maps draw `Nation(Beastmen)`, whose reference look is unobserved.
    ConquestBeastmen,
    Jeuno,
    Adoulin,
    AhtUrhgan,
    /// An area whose controller has not been received.
    Unknown,
    /// A region of the Besieged map whose data the server marks unavailable:
    /// the unknown marker on a round badge.
    Unavailable,
    /// The holder of the Astral Candescence on the Besieged map.
    Candescence,
    /// A name with no marker.
    Blank,
}

/// The crest for a marker: nations and the beastmen carry one; neutral and
/// unrecognized control stay plain markers.
fn crest_for(control: Option<ConquestControl>) -> Option<Crest> {
    match control? {
        c @ (ConquestControl::SanDOria | ConquestControl::Bastok | ConquestControl::Windurst) => {
            Some(Crest::Nation(c))
        }
        ConquestControl::Beastmen => Some(Crest::ConquestBeastmen),
        ConquestControl::Neutral | ConquestControl::Unknown(_) => None,
    }
}

fn crest_bar(width: f32, height: f32, color: Color) -> impl Bundle {
    (
        Node {
            width: Val::Percent(width),
            height: Val::Percent(height),
            flex_shrink: 0.0,
            ..default()
        },
        BackgroundColor(color),
    )
}

/// The marker of a region: its controller's crest, or a small white orb where
/// no side controls it.
fn region_style(control: Option<ConquestControl>) -> MarkerStyle {
    let neutral = control == Some(ConquestControl::Neutral);
    MarkerStyle {
        size: if neutral { ORB } else { CREST },
        round: neutral,
        color: if neutral {
            style::theme::TEXT
        } else {
            control_color(control)
        },
        label: style::theme::TEXT,
        crest: crest_for(control),
    }
}

/// The face and rim of a crest's square.
fn crest_frame(crest: Crest) -> (Color, Color) {
    match crest {
        Crest::ConquestBeastmen => (
            style::theme::CONQUEST_BEASTMEN_FACE,
            style::theme::DANGER.lighter(0.1),
        ),
        Crest::Nation(ConquestControl::Beastmen) => (
            style::theme::TEXT.darker(0.1),
            style::theme::DANGER.lighter(0.1),
        ),
        Crest::Nation(ConquestControl::Bastok) => {
            (Color::WHITE, control_color(Some(ConquestControl::Bastok)))
        }
        Crest::Nation(ConquestControl::Windurst) => (
            style::theme::WARN.lighter(0.2),
            style::theme::WARN.darker(0.3),
        ),
        Crest::Nation(control) => (control_color(Some(control)), Color::BLACK.with_alpha(0.7)),
        Crest::Jeuno => (Color::WHITE, style::theme::COIN_EDGE),
        Crest::Adoulin => (
            control_color(Some(ConquestControl::Bastok)).darker(0.2),
            style::theme::COIN_EDGE,
        ),
        Crest::AhtUrhgan => (
            Color::BLACK.with_alpha(0.9),
            style::theme::DANGER.rotate_hue(20.0),
        ),
        Crest::Unknown => (Color::BLACK.with_alpha(0.8), style::theme::MUTED),
        Crest::Unavailable => (Color::BLACK.with_alpha(0.8), Color::BLACK.with_alpha(0.9)),
        Crest::Candescence => (style::theme::COIN_FACE, style::theme::TEXT),
        Crest::Blank => (Color::NONE, Color::NONE),
    }
}

/// The ring and dot of a beastmen crest.
fn beastmen_ink(crest: Crest) -> Color {
    if crest == Crest::ConquestBeastmen {
        style::theme::CONQUEST_BEASTMEN_INK
    } else {
        Color::BLACK
    }
}

pub(super) fn spawn_crest(point: &mut ChildSpawnerCommands, size: Length, crest: Crest) {
    if crest == Crest::Blank {
        return;
    }
    let (face, rim) = crest_frame(crest);
    let ink = beastmen_ink(crest);
    let border_radius = if crest == Crest::Unavailable {
        BorderRadius::MAX
    } else {
        BorderRadius::ZERO
    };
    point
        .spawn((
            Node {
                width: size.val(),
                height: size.val(),
                flex_shrink: 0.0,
                border: UiRect::all(Length::points(1.0).val()),
                border_radius,
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                row_gap: Val::Percent(6.0),
                ..default()
            },
            BackgroundColor(face),
            BorderColor::all(rim),
        ))
        .with_children(|face| match crest {
            Crest::Nation(ConquestControl::SanDOria) => {
                face.spawn(crest_bar(24.0, 18.0, style::theme::COIN_FACE));
                face.spawn(Node {
                    width: Val::Percent(84.0),
                    height: Val::Percent(46.0),
                    flex_shrink: 0.0,
                    justify_content: JustifyContent::SpaceBetween,
                    ..default()
                })
                .with_children(|wings| {
                    wings.spawn(crest_bar(26.0, 100.0, style::theme::DANGER.darker(0.45)));
                    wings.spawn(crest_bar(26.0, 100.0, style::theme::DANGER.darker(0.45)));
                });
            }
            Crest::Nation(ConquestControl::Beastmen) | Crest::ConquestBeastmen => {
                face.spawn((
                    Node {
                        width: Val::Percent(62.0),
                        height: Val::Percent(62.0),
                        flex_shrink: 0.0,
                        border: UiRect::all(Length::points(2.0).val()),
                        border_radius: BorderRadius::MAX,
                        align_items: AlignItems::Center,
                        justify_content: JustifyContent::Center,
                        ..default()
                    },
                    BorderColor::all(ink),
                ))
                .with_children(|ring| {
                    ring.spawn((
                        Node {
                            width: Val::Percent(40.0),
                            height: Val::Percent(40.0),
                            border_radius: BorderRadius::MAX,
                            ..default()
                        },
                        BackgroundColor(ink),
                    ));
                });
            }
            Crest::Jeuno => {
                let grey = style::theme::MUTED.darker(0.1);
                face.spawn(crest_bar(70.0, 14.0, grey));
                face.spawn(crest_bar(44.0, 14.0, grey));
                face.spawn(crest_bar(18.0, 22.0, grey));
            }
            Crest::Adoulin => {
                let silver = style::theme::TEXT.darker(0.05);
                face.spawn(Node {
                    width: Val::Percent(90.0),
                    height: Val::Percent(80.0),
                    flex_shrink: 0.0,
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    ..default()
                })
                .with_children(|wings| {
                    wings.spawn(crest_bar(14.0, 80.0, silver));
                    wings
                        .spawn(Node {
                            width: Val::Percent(56.0),
                            height: Val::Percent(100.0),
                            flex_direction: FlexDirection::Column,
                            align_items: AlignItems::Center,
                            ..default()
                        })
                        .with_children(|body| {
                            body.spawn((
                                Node {
                                    width: Val::Percent(64.0),
                                    height: Val::Percent(36.0),
                                    flex_shrink: 0.0,
                                    border_radius: BorderRadius::MAX,
                                    ..default()
                                },
                                BackgroundColor(style::theme::COIN_FACE),
                            ));
                            body.spawn((
                                Node {
                                    width: Val::Percent(100.0),
                                    height: Val::Percent(60.0),
                                    flex_shrink: 0.0,
                                    border_radius: BorderRadius::bottom(Val::Percent(50.0)),
                                    ..default()
                                },
                                BackgroundColor(silver),
                            ));
                        });
                    wings.spawn(crest_bar(14.0, 80.0, silver));
                });
            }
            Crest::AhtUrhgan => {
                let grey = style::theme::TEXT.darker(0.4);
                face.spawn(Node {
                    width: Val::Percent(80.0),
                    height: Val::Percent(26.0),
                    flex_shrink: 0.0,
                    justify_content: JustifyContent::SpaceBetween,
                    ..default()
                })
                .with_children(|horns| {
                    horns.spawn(crest_bar(34.0, 100.0, grey));
                    horns.spawn(crest_bar(34.0, 100.0, grey));
                });
                face.spawn((
                    Node {
                        width: Val::Percent(84.0),
                        height: Val::Percent(52.0),
                        flex_shrink: 0.0,
                        border: UiRect::all(Length::points(2.0).val()),
                        border_radius: BorderRadius::MAX,
                        align_items: AlignItems::Center,
                        justify_content: JustifyContent::Center,
                        ..default()
                    },
                    BorderColor::all(grey),
                ))
                .with_children(|ring| {
                    ring.spawn(crest_bar(24.0, 50.0, grey));
                });
            }
            Crest::Unknown | Crest::Unavailable => {
                face.spawn((
                    Text::new("?"),
                    style::text_font(Length::points(9.0)),
                    TextColor(style::theme::TEXT),
                ));
            }
            Crest::Candescence => {
                face.spawn((
                    Node {
                        width: Val::Percent(45.0),
                        height: Val::Percent(45.0),
                        border_radius: BorderRadius::MAX,
                        ..default()
                    },
                    BackgroundColor(Color::WHITE),
                ));
            }
            Crest::Blank => {}
            Crest::Nation(ConquestControl::Bastok) => {
                let blue = control_color(Some(ConquestControl::Bastok)).darker(0.2);
                face.spawn((
                    Node {
                        width: Val::Percent(78.0),
                        height: Val::Percent(78.0),
                        flex_shrink: 0.0,
                        border_radius: BorderRadius::MAX,
                        align_items: AlignItems::Center,
                        justify_content: JustifyContent::Center,
                        ..default()
                    },
                    BackgroundColor(blue),
                ))
                .with_children(|disc| {
                    disc.spawn((
                        Node {
                            width: Val::Percent(40.0),
                            height: Val::Percent(64.0),
                            border_radius: BorderRadius::MAX,
                            ..default()
                        },
                        BackgroundColor(Color::WHITE.with_alpha(0.7)),
                    ));
                });
            }
            Crest::Nation(_) => {
                let green = style::theme::GOOD.darker(0.25);
                face.spawn(crest_bar(80.0, 14.0, green));
                face.spawn(crest_bar(56.0, 14.0, green));
                face.spawn(crest_bar(16.0, 30.0, green));
                face.spawn(crest_bar(44.0, 12.0, green));
            }
        });
}

pub(super) fn spawn_marker(
    map: &mut ChildSpawnerCommands,
    position: Vec2,
    name: &str,
    side: LabelSide,
    marker: MarkerStyle,
) {
    map.spawn(anchor(position)).with_children(|point| {
        if let Some(crest) = marker.crest {
            spawn_crest(point, marker.size, crest);
        } else {
            point.spawn((
                Node {
                    width: marker.size.val(),
                    height: marker.size.val(),
                    flex_shrink: 0.0,
                    border: UiRect::all(Length::points(1.0).val()),
                    border_radius: if marker.round {
                        BorderRadius::MAX
                    } else {
                        BorderRadius::all(Length::points(2.0).val())
                    },
                    ..default()
                },
                BackgroundColor(marker.color),
                BorderColor::all(Color::BLACK.with_alpha(0.7)),
            ));
        }
        if name.is_empty() {
            return;
        }
        point.spawn(side_box(side)).with_children(|label| {
            label.spawn((
                Text::new(name),
                style::text_font(MARKER_LABEL_SIZE),
                list_row_face(),
                style::text_outline(),
                TextColor(marker.label),
                TextLayout {
                    linebreak: LineBreak::NoWrap,
                    ..default()
                },
                Node {
                    flex_shrink: 0.0,
                    margin: label_margin(side, marker.size),
                    ..default()
                },
            ));
        });
    });
}

/// The hand to the left of the cursor's point, and a hollow square on the
/// point while it selects nothing.
pub(super) fn spawn_cursor(map: &mut ChildSpawnerCommands, position: Vec2, selecting: bool) {
    map.spawn((CursorNode, anchor(position)))
        .with_children(|point| {
            if !selecting {
                point.spawn((
                    Node {
                        width: BADGE.val(),
                        height: BADGE.val(),
                        flex_shrink: 0.0,
                        border: UiRect::all(Length::points(1.0).val()),
                        ..default()
                    },
                    BorderColor::all(style::theme::CURSOR),
                ));
            }
            point
                .spawn(side_box(LabelSide::Left))
                .with_children(|hand| {
                    hand.spawn(Node {
                        width: Length::points(super::menu_cell_art::OWNED_POINTER_SIZE.x).val(),
                        height: Length::points(super::menu_cell_art::OWNED_POINTER_SIZE.y).val(),
                        flex_shrink: 0.0,
                        margin: side_margin(LabelSide::Left),
                        ..default()
                    })
                    .with_children(super::menu_cell_art::spawn_owned_pointer_graphic);
                });
        });
}

/// The map sheet of a Region Info page.
pub(super) fn region_sheet(image: Handle<Image>) -> ImageNode {
    ImageNode {
        image,
        image_mode: NodeImageMode::Stretch,
        color: style::theme::REGION_SHEET_TINT.with_alpha(REGION_SHEET_ALPHA),
        ..default()
    }
}

/// The black scrim between the scene and a Region Info map sheet.
pub(super) fn region_sheet_scrim() -> BackgroundColor {
    BackgroundColor(Color::BLACK.with_alpha(map_backdrop_alpha(REGION_SHEET_ALPHA)))
}

fn spawn_map(
    commands: &mut Commands,
    locations: &ConquestMapLocations,
    key: &SurfaceKey,
    view: &MapView,
) {
    let world = key.world.as_ref();
    let mut map_node = Node {
        position_type: PositionType::Absolute,
        width: Val::Vh(MAP_SIDE * 100.0),
        height: Val::Vh(MAP_SIDE * 100.0),
        ..default()
    };
    place_map(&mut map_node, view);
    commands
        .spawn((
            InGameEntity,
            Surface(key.clone()),
            super::menu::CoversCommandMenu,
            HudPlace::at(HudRegion::Window),
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                overflow: Overflow::clip(),
                ..default()
            },
            region_sheet_scrim(),
            ZIndex(style::WINDOW_Z - 2),
        ))
        .with_children(|root| {
            root.spawn((MapNode, region_sheet(key.image.clone()), map_node))
                .with_children(|map| {
                    if key.intro {
                        return;
                    }
                    if let Some(ConquestMarker::Region(region)) = key.selected {
                        let color =
                            control_color(control_of(ConquestMarker::Region(region), world));
                        for locality in locations
                            .localities
                            .iter()
                            .filter(|entry| entry.region == region)
                        {
                            spawn_marker(
                                map,
                                locality.map_position,
                                &locality.name,
                                locality.label_side,
                                MarkerStyle {
                                    size: ORB,
                                    round: true,
                                    color,
                                    label: style::theme::TEXT,
                                    crest: None,
                                },
                            );
                        }
                    }
                    for (index, region) in locations.regions.iter().enumerate() {
                        let control = control_of(ConquestMarker::Region(index), world);
                        spawn_marker(
                            map,
                            region.map_position,
                            &region.name,
                            region.label_side,
                            region_style(control),
                        );
                    }
                    for (index, city) in locations.cities.iter().enumerate() {
                        let control = control_of(ConquestMarker::City(index), world);
                        spawn_marker(
                            map,
                            city.map_position,
                            &city.name,
                            city.label_side,
                            MarkerStyle {
                                size: CREST,
                                round: false,
                                color: control
                                    .map_or(style::theme::TEXT, |c| control_color(Some(c))),
                                label: style::theme::CITY_LABEL,
                                crest: crest_for(control).or(Some(Crest::Jeuno)),
                            },
                        );
                    }
                    spawn_cursor(map, view.cursor.position, key.selected.is_some());
                });
        });
}

fn panel_frame(key: &SurfaceKey, place: HudPlace) -> impl Bundle {
    (Surface(key.clone()), map_panel_frame(place))
}

/// A framed column panel drawn over a Region Info map.
pub(super) fn map_panel_frame(place: HudPlace) -> impl Bundle {
    framed_column(place, UiRect::ZERO)
}

/// The points box of a Region Info map, first in the right column. The
/// party panel's title stands above its top rule, so the box keeps that
/// protrusion clear below it.
pub(super) fn points_box_frame() -> impl Bundle {
    framed_column(
        HudPlace::at(HudRegion::RightColumn).order(0),
        UiRect::bottom(style::space::TITLE_PROTRUSION.val()),
    )
}

fn framed_column(place: HudPlace, margin: UiRect) -> impl Bundle {
    let (mut node, background, border) = chrome::menu_frame();
    node.min_width = style::space::PANEL_WIDTH.val();
    node.flex_direction = FlexDirection::Column;
    node.align_items = AlignItems::Stretch;
    node.padding = UiRect::all(style::space::GUTTER.val());
    node.margin = margin;
    (
        InGameEntity,
        place,
        GlobalZIndex(style::HUD_PANEL_Z),
        node,
        background,
        border,
    )
}

/// The spacing of one panel line of `text` at `size` in `room`:
/// [`PANEL_TRACKING_PX`], tightened as far as [`text_size::NARROW_TRACKING_PX`]
/// to keep the line in its room. A line that does not fit even then keeps the
/// full spacing, and its panel widens.
fn panel_tracking(text: &str, size: Length, room: Length) -> f32 {
    let spare = room.pt() - menu_text_width_px(text, size.pt());
    let fitted = spare / text.chars().count().max(1) as f32;
    if fitted < text_size::NARROW_TRACKING_PX {
        PANEL_TRACKING_PX
    } else {
        fitted.min(PANEL_TRACKING_PX)
    }
}

/// The width of `text` as a panel line that has room to spare.
pub(super) fn panel_text_width(text: &str) -> Length {
    Length::points(
        menu_text_width_px(text, PANEL_TEXT_SIZE.pt())
            + PANEL_TRACKING_PX * text.chars().count() as f32,
    )
}

/// A panel line in the italic menu face, fitted to the panel's width.
pub(super) fn panel_text(text: impl Into<String>, color: Color, node: Node) -> impl Bundle {
    sized_panel_text(text, color, PANEL_TEXT_SIZE, PANEL_TEXT_ROOM, node)
}

/// [`panel_text`] at another size, or for a line that shares the panel's width.
pub(super) fn sized_panel_text(
    text: impl Into<String>,
    color: Color,
    size: Length,
    room: Length,
    node: Node,
) -> impl Bundle {
    let text = text.into();
    let tracking = LetterSpacing::Px(panel_tracking(&text, size, room));
    (
        Text::new(text),
        style::text_font(size),
        tracking,
        MenuLabelFace,
        TextColor(color),
        TextLayout {
            linebreak: LineBreak::NoWrap,
            ..default()
        },
        node,
    )
}

fn spawn_points(commands: &mut Commands, key: &SurfaceKey) {
    commands
        .spawn((
            WindowIdentity::new("conquest-points"),
            Surface(key.clone()),
            points_box_frame(),
        ))
        .with_children(|panel| {
            panel.spawn(panel_text(
                "Conquest Points",
                style::theme::TITLE,
                Node::default(),
            ));
            if let Some(points) = &key.points {
                panel.spawn(panel_text(
                    points.value.to_string(),
                    style::theme::TEXT,
                    Node {
                        align_self: AlignSelf::End,
                        ..default()
                    },
                ));
            }
        });
}

fn spawn_panel(commands: &mut Commands, key: &SurfaceKey) {
    let in_selected_region =
        key.selected.is_some() && key.selected == key.current && key.current_locality;
    let lines = panel_lines(key.selected, key.world.as_ref(), in_selected_region);
    if lines.is_empty() {
        return;
    }
    let indent = || Node {
        margin: UiRect::left(style::space::GUTTER.val()),
        ..default()
    };
    let leader = key
        .world
        .as_ref()
        .and_then(|world| leading_share(&world.current_shares));
    commands
        .spawn((
            WindowIdentity::new("conquest-panel"),
            panel_frame(key, HudPlace::at(HudRegion::RightMenus)),
        ))
        .with_children(|panel| {
            let mut bars = 0;
            for line in lines {
                match line {
                    PanelLine::Heading(text) => {
                        let size = if text == "Regional Influence" {
                            CONDENSED_HEADING_SIZE
                        } else {
                            PANEL_TEXT_SIZE
                        };
                        panel.spawn(sized_panel_text(
                            text,
                            style::theme::TITLE,
                            size,
                            PANEL_TEXT_ROOM,
                            Node::default(),
                        ));
                    }
                    PanelLine::Value(text) => {
                        panel.spawn(panel_text(text, style::theme::TEXT, indent()));
                    }
                    PanelLine::Sentence(text) => {
                        panel
                            .spawn(panel_text(
                                text,
                                style::theme::TEXT,
                                Node {
                                    width: SENTENCE_WIDTH.val(),
                                    min_height: TIER_ROWS_HEIGHT.val(),
                                    ..indent()
                                },
                            ))
                            .insert(TextLayout {
                                justify: Justify::Center,
                                linebreak: LineBreak::WordBoundary,
                            });
                    }
                    PanelLine::Days(text) => {
                        panel.spawn(panel_text(
                            text,
                            style::theme::TEXT,
                            Node {
                                align_self: AlignSelf::End,
                                ..default()
                            },
                        ));
                    }
                    PanelLine::Bar(name, share) => {
                        let leads = leader == Some(bars);
                        bars += 1;
                        let color = if leads {
                            style::theme::CONQUEST_LEADER_NAME
                        } else {
                            style::theme::TEXT
                        };
                        panel.spawn(panel_text(name, color, indent()));
                        spawn_influence_bar(panel, share, leads);
                    }
                    PanelLine::Tier(tier) => spawn_influence_tier(panel, tier),
                }
            }
        });
}

/// Room left of an influence bar and right of it; the bar sits inside the
/// nation names.
const BAR_INSET_LEFT: Length = Length::points(26.0);
const BAR_INSET_RIGHT: Length = Length::points(6.0);
const BAR_TRACK_HEIGHT: Length = Length::points(4.0);
const BAR_CAP_WIDTH: Length = Length::points(4.0);
const BAR_CAP_HEIGHT: Length = Length::points(7.0);
/// The olive bevel of a bar's end cap, lit from above.
const BAR_CAP_STOPS: [Color; 2] = [Color::srgb_u8(146, 156, 104), Color::srgb_u8(64, 52, 30)];

/// Narrower than the panel's other lines, so the sentence breaks after
/// "beastmen" and the panel keeps its width.
const SENTENCE_WIDTH: Length = Length::points(92.0);
/// Three nation names and their tier rows, with the gaps between them.
const TIER_ROWS_HEIGHT: Length = Length::points(89.0);
/// The panel's longest heading, set to fit the panel's width.
const CONDENSED_HEADING_SIZE: Length = Length::points(10.0);

const TIER_ARROW_WIDTH: Length = Length::points(7.0);
const TIER_ARROW_HEIGHT: Length = Length::points(11.0);
/// A turned arrow is drawn smaller, to stand no larger than an upright one.
const DIAGONAL_ARROW_SCALE: f32 = 0.75;
/// The bars of an arrow pointing up, tip first, as percent of its box: the
/// head widens in steps down to the shaft.
const ARROW_BARS: [(f32, f32); 6] = [
    (20.0, 11.0),
    (40.0, 11.0),
    (60.0, 11.0),
    (80.0, 11.0),
    (100.0, 11.0),
    (40.0, 45.0),
];

/// A block arrow of Kuluu's own bars, turned `turn` degrees clockwise.
fn spawn_tier_arrow(row: &mut ChildSpawnerCommands, turn: f32, color: Color) {
    let scale = if turn % 90.0 == 0.0 {
        1.0
    } else {
        DIAGONAL_ARROW_SCALE
    };
    row.spawn((
        Node {
            width: TIER_ARROW_WIDTH.val(),
            height: TIER_ARROW_HEIGHT.val(),
            flex_shrink: 0.0,
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            ..default()
        },
        UiTransform {
            rotation: Rot2::degrees(turn),
            scale: Vec2::splat(scale),
            ..UiTransform::IDENTITY
        },
    ))
    .with_children(|arrow| {
        for (width, height) in ARROW_BARS {
            arrow.spawn(crest_bar(width, height, color));
        }
    });
}

/// A tier's arrow and word, set at the right edge.
fn spawn_influence_tier(panel: &mut ChildSpawnerCommands, tier: usize) {
    let (turn, word) = INFLUENCE_TIERS[tier];
    panel
        .spawn(Node {
            align_self: AlignSelf::End,
            align_items: AlignItems::Center,
            column_gap: style::space::GUTTER.times(2.0).val(),
            ..default()
        })
        .with_children(|row| {
            spawn_tier_arrow(row, turn, style::theme::INFLUENCE_TIER_ARROWS[tier]);
            row.spawn(panel_text(word, style::theme::TEXT, Node::default()));
        });
}

/// One influence track between two end caps, filled to `share` percent. The
/// leading side's track is lighter and its fill brighter.
fn spawn_influence_bar(panel: &mut ChildSpawnerCommands, share: u8, leads: bool) {
    let (track, fill) = if leads {
        (style::theme::CONQUEST_LEADER_TRACK, style::bar::HP_FILL)
    } else {
        (
            style::theme::CONQUEST_TRACK,
            style::theme::CONQUEST_TRAILING_FILL,
        )
    };
    let cap = |left: bool| {
        let round = Length::points(BAR_CAP_HEIGHT.pt() / 2.0).val();
        let (near, far) = if left {
            (round, Val::ZERO)
        } else {
            (Val::ZERO, round)
        };
        (
            Node {
                width: BAR_CAP_WIDTH.val(),
                height: BAR_CAP_HEIGHT.val(),
                flex_shrink: 0.0,
                border_radius: BorderRadius {
                    top_left: near.into(),
                    bottom_left: near.into(),
                    top_right: far.into(),
                    bottom_right: far.into(),
                },
                ..default()
            },
            BackgroundGradient::from(LinearGradient::to_bottom(vec![
                ColorStop::percent(BAR_CAP_STOPS[0], 20.0),
                ColorStop::percent(BAR_CAP_STOPS[1], 100.0),
            ])),
        )
    };
    panel
        .spawn(Node {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            margin: UiRect::new(
                BAR_INSET_LEFT.val(),
                BAR_INSET_RIGHT.val(),
                Val::ZERO,
                Val::ZERO,
            ),
            ..default()
        })
        .with_children(|bar| {
            bar.spawn(cap(true));
            bar.spawn((
                Node {
                    height: BAR_TRACK_HEIGHT.val(),
                    flex_grow: 1.0,
                    ..default()
                },
                BackgroundColor(track),
            ))
            .with_child((
                Node {
                    width: Val::Percent(f32::from(share.min(100))),
                    height: Val::Percent(100.0),
                    ..default()
                },
                BackgroundColor(fill),
            ));
            bar.spawn(cap(false));
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_render_ui::input_mode::MenuStack;
    use std::sync::Arc;

    fn world() -> ConquestWorld {
        let mut controls = [ConquestControl::Neutral; 19];
        controls[0] = ConquestControl::Beastmen;
        controls[8] = ConquestControl::Bastok;
        let mut influence = [0; 19];
        influence[0] = INFLUENCE_BEASTMEN_DOMINANT;
        influence[8] = 0x15;
        influence[9] = 0x41;
        ConquestWorld {
            besieged: None,
            ranks: [2, 1, 2],
            controls,
            influence,
            current_shares: [0; 4],
            tally_days: 146,
            receipt: 1,
        }
    }

    fn page(page: super::super::menu_navigation::MenuPageId) -> InputMode {
        InputMode::Menu(MenuStack::direct(MenuKind::Provided {
            route: MenuRoute::RegionInfo,
            page,
        }))
    }

    #[test]
    fn omitted_content_keeps_the_presenter_unavailable() {
        let mut app = App::new();
        app.init_resource::<InputMode>()
            .init_resource::<SceneState>()
            .add_plugins(ConquestPresentationPlugin);
        app.update();
        assert!(!app.world().resource::<ConquestPresentationReady>().0);
    }

    #[test]
    fn a_composition_without_scene_or_input_mode_keeps_the_map_closed() {
        let mut app = App::new();
        app.add_plugins(ConquestPresentationPlugin);
        app.update();
        assert!(!app.world().resource::<ConquestPresentationReady>().0);
        assert!(app.world().resource::<ConquestView>().0.is_none());
    }

    #[test]
    fn map_page_is_distinct_from_the_region_selector() {
        assert!(map_open(&page(CONQUEST_PAGE)));
        assert!(!map_open(&page(
            super::super::menu_navigation::MenuPageId::ROOT
        )));
        assert!(!map_open(&InputMode::World));
    }

    #[test]
    fn help_names_the_controller_under_the_cursor() {
        let world = world();
        let help = |marker| help_for(marker, Some(&world));
        assert_eq!(help(None), "");
        assert_eq!(
            help(Some(ConquestMarker::City(0))),
            "This region is currently under the control of San d'Oria."
        );
        assert_eq!(
            help(Some(ConquestMarker::City(3))),
            "This region is currently under the control of Jeuno."
        );
        assert_eq!(
            help(Some(ConquestMarker::Region(0))),
            "This region is under the control of the beastmen."
        );
        assert_eq!(
            help(Some(ConquestMarker::Region(2))),
            "This region is not under any country's control."
        );
        assert_eq!(
            help(Some(ConquestMarker::Region(8))),
            "This region is currently under the control of Bastok."
        );
        assert_eq!(help_for(Some(ConquestMarker::Region(8)), None), "");
    }

    #[test]
    fn the_ranking_lists_nations_by_rank_and_ties_in_lane_order() {
        use PanelLine::{Heading, Value};
        assert_eq!(
            panel_lines(None, Some(&world()), false),
            [
                Heading("Balance of Power".into()),
                Value("1. Bastok".into()),
                Value("2. San d'Oria".into()),
                Value("2. Windurst".into()),
            ]
        );
        let mut unranked = world();
        unranked.ranks = [0, 1, 2];
        assert!(panel_lines(None, Some(&unranked), false).is_empty());
        assert!(panel_lines(None, None, false).is_empty());
    }

    #[test]
    fn a_region_panel_shows_only_the_observed_influence_forms() {
        use PanelLine::{Bar, Days, Heading, Value};
        let mut world = world();
        world.current_shares = [60, 30, 10, 0];
        let lines = |region, inside| {
            panel_lines(Some(ConquestMarker::Region(region)), Some(&world), inside)
        };
        assert_eq!(
            lines(0, false),
            [
                Heading("Regional Control".into()),
                Value("Beastmen".into()),
                Heading("Next tally in".into()),
                Days("146 days.".into()),
                Heading("Regional Influence".into()),
                PanelLine::Sentence("The beastmen are dominant.".into()),
            ]
        );
        assert_eq!(lines(2, false).len(), 11);
        assert_eq!(
            lines(2, false)[5..7],
            [Value("San d'Oria".into()), PanelLine::Tier(0)]
        );
        // A byte above the three packed tiers, other than 0x40, shows no rows.
        assert_eq!(
            lines(9, false).last(),
            Some(&Heading("Regional Influence".into()))
        );
        assert_eq!(
            lines(0, true)[5..],
            [
                Bar("San d'Oria".into(), 60),
                Bar("Bastok".into(), 30),
                Bar("Windurst".into(), 10),
                Bar("Beastmen".into(), 0),
            ]
        );
        assert!(panel_lines(Some(ConquestMarker::City(0)), Some(&world), false).is_empty());
    }

    #[test]
    fn the_context_panel_stays_top_right_in_either_cursor_half() {
        const ASPECT: f32 = 16.0 / 9.0;
        let Some(root) = super::super::conquest_map::install_with_localities() else {
            return;
        };
        let mut app = App::new();
        let mut scene = SceneState::default();
        scene.snapshot.zone_id = Some(100);
        scene.snapshot.conquest_world = Some(world());
        app.insert_resource(page(CONQUEST_PAGE))
            .insert_resource(scene)
            .insert_resource(UiElementDatRoot(Some(Arc::new(root))))
            .init_resource::<ConquestMapContent>()
            .init_resource::<Assets<Image>>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<Time>()
            .add_plugins(ConquestPresentationPlugin);
        app.world_mut().spawn((
            Window {
                resolution: (1280, 720).into(),
                ..default()
            },
            PrimaryWindow,
        ));
        app.update();
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs_f32(RANKING_INTRO_SECONDS));
        app.update();
        // The context panel is the framed surface outside the points box's column.
        let panel_places = |app: &mut App| -> Vec<HudRegion> {
            app.world_mut()
                .query_filtered::<&HudPlace, With<GlobalZIndex>>()
                .iter(app.world())
                .map(|place| place.region)
                .filter(|region| *region != HudRegion::RightColumn)
                .collect()
        };
        assert_eq!(panel_places(&mut app), [HudRegion::RightMenus]);
        // Window widths inside the band where the map does not scroll.
        for share in [0.7, 0.25] {
            let mut view = app.world_mut().resource_mut::<ConquestView>();
            let map_view = &mut view.0.as_mut().expect("an open map").map;
            map_view.origin.x = share * ASPECT - map_view.cursor.position.x * MAP_SIDE;
            app.update();
            assert_eq!(
                panel_places(&mut app),
                [HudRegion::RightMenus],
                "cursor at {share}"
            );
        }
    }

    /// The entities under the context panel of region 8, in tree order.
    fn region_panel(world: ConquestWorld, inside: bool) -> (World, Vec<Entity>) {
        use bevy::ecs::system::RunSystemOnce;
        let selected = Some(ConquestMarker::Region(8));
        let key = SurfaceKey {
            world: Some(world),
            points: None,
            image: Handle::default(),
            selected,
            current: selected.filter(|_| inside),
            current_locality: inside,
            intro: false,
        };
        let mut ecs = World::new();
        ecs.run_system_once(move |mut commands: Commands| spawn_panel(&mut commands, &key))
            .unwrap();
        let root = ecs
            .query_filtered::<Entity, With<Surface>>()
            .single(&ecs)
            .expect("one panel");
        let mut tree = vec![root];
        let mut next = 0;
        while next < tree.len() {
            let children: Vec<Entity> = ecs
                .get::<Children>(tree[next])
                .map(|children| children.iter().collect())
                .unwrap_or_default();
            tree.splice(next + 1..next + 1, children);
            next += 1;
        }
        (ecs, tree)
    }

    fn texts_after_influence(world: ConquestWorld) -> Vec<String> {
        let (ecs, tree) = region_panel(world, false);
        tree.iter()
            .filter_map(|entity| ecs.get::<Text>(*entity).map(|text| text.0.clone()))
            .skip_while(|text| text != "Regional Influence")
            .skip(1)
            .collect()
    }

    #[test]
    fn the_influence_byte_packs_one_tier_for_each_nation() {
        const WORDS: [&str; 4] = ["Minimal", "Minor", "Major", "Dominant"];
        let rows = |tiers: [usize; 3]| -> Vec<String> {
            NATIONS
                .iter()
                .zip(tiers)
                .flat_map(|((name, _), tier)| [*name, WORDS[tier]])
                .map(str::to_string)
                .collect()
        };
        for byte in 0..64_u8 {
            let mut world = world();
            world.influence[8] = byte;
            let tiers = [byte % 4, byte / 4 % 4, byte / 16].map(usize::from);
            assert_eq!(texts_after_influence(world), rows(tiers), "byte {byte}");
        }
        let mut world = world();
        world.influence[8] = INFLUENCE_BEASTMEN_DOMINANT;
        assert_eq!(texts_after_influence(world), ["The beastmen are dominant."]);
    }

    #[test]
    fn the_own_region_bars_fill_by_each_share() {
        for shares in [[60, 30, 10, 0], [10, 10, 80, 0]] {
            let mut world = world();
            world.current_shares = shares;
            let (ecs, tree) = region_panel(world, true);
            let fills: Vec<Val> = tree
                .iter()
                .filter_map(|entity| ecs.get::<Node>(*entity))
                .map(|node| node.width)
                .filter(|width| matches!(width, Val::Percent(_)))
                .collect();
            assert_eq!(fills, shares.map(|share| Val::Percent(f32::from(share))));
        }
    }

    /// docs/conquest-influence-bell-idle-paired-implement-084c-w410-20261225.json,
    /// `zdd_23_9_conquest.states`: the reference frames on open highlight the largest share.
    #[test]
    fn the_largest_share_leads_and_no_share_leads_an_empty_region() {
        assert_eq!(leading_share(&[60, 30, 10, 0]), Some(0));
        assert_eq!(leading_share(&[10, 10, 80, 0]), Some(2));
        assert_eq!(leading_share(&[30, 15, 5, 50]), Some(3));
        assert_eq!(leading_share(&[40, 40, 20, 0]), Some(0));
        assert_eq!(leading_share(&[0; 4]), None);
    }

    #[test]
    fn the_leading_row_alone_is_highlighted() {
        for (shares, leader) in [([60, 30, 10, 0], 0), ([10, 10, 80, 0], 2)] {
            let mut world = world();
            world.current_shares = shares;
            let (ecs, tree) = region_panel(world, true);
            let color = |entity: Entity| ecs.get::<BackgroundColor>(entity).unwrap().0;
            let fills: Vec<Entity> = tree
                .iter()
                .copied()
                .filter(|entity| {
                    ecs.get::<Node>(*entity)
                        .is_some_and(|node| matches!(node.width, Val::Percent(_)))
                })
                .collect();
            let tracks: Vec<Entity> = fills
                .iter()
                .map(|fill| ecs.get::<ChildOf>(*fill).unwrap().parent())
                .collect();
            let names: Vec<Color> = tree
                .iter()
                .filter(|entity| {
                    ecs.get::<Text>(**entity).is_some_and(|text| {
                        NATIONS.iter().any(|(name, _)| *name == text.0) || text.0 == "Beastmen"
                    })
                })
                .map(|entity| ecs.get::<TextColor>(*entity).unwrap().0)
                .collect();
            // The panel's controller line is a nation name too.
            let names = &names[names.len() - 4..];
            let other = (leader + 1) % 4;
            for row in 0..4 {
                let lit = row == leader;
                let like = if lit { leader } else { other };
                assert_eq!(color(fills[row]), color(fills[like]), "fill {row}");
                assert_eq!(color(tracks[row]), color(tracks[like]), "track {row}");
                assert_eq!(names[row], names[like], "name {row}");
            }
            assert_ne!(color(fills[leader]), color(fills[other]));
            assert_ne!(color(tracks[leader]), color(tracks[other]));
            assert_ne!(names[leader], names[other]);
        }
    }

    /// The same record: B_zulk3_ref.png draws block arrows about 11 pixels
    /// high at 720 lines, one direction for each tier.
    #[test]
    fn each_tier_draws_a_block_arrow_turned_to_its_direction() {
        // Tiers 0, 1 and 2 for San d'Oria, Bastok and Windurst; then 3.
        for (byte, turns) in [(0x24, [180.0, 135.0, 45.0]), (0x03, [0.0, 180.0, 180.0])] {
            let mut world = world();
            world.influence[8] = byte;
            let (ecs, tree) = region_panel(world, false);
            let arrows: Vec<(&Node, &UiTransform)> = tree
                .iter()
                .filter_map(|entity| {
                    Some((ecs.get::<Node>(*entity)?, ecs.get::<UiTransform>(*entity)?))
                })
                .filter(|(node, _)| node.height == Length::points(11.0).val())
                .collect();
            assert_eq!(arrows.len(), 3, "byte {byte}");
            for ((_, transform), turn) in arrows.iter().zip(turns) {
                assert!(transform.rotation.angle_to(Rot2::degrees(turn)).abs() < 1e-3);
            }
        }
    }

    /// The same record, `norvallen_beastmen_byte_64`: B_norv_ref.png keeps the
    /// panel's width and height and breaks the sentence over two lines.
    #[test]
    fn the_beastmen_sentence_wraps_inside_the_panel() {
        let mut world = world();
        world.influence[8] = INFLUENCE_BEASTMEN_DOMINANT;
        let (ecs, tree) = region_panel(world, false);
        let sentence = *tree
            .iter()
            .find(|entity| {
                ecs.get::<Text>(**entity)
                    .is_some_and(|text| text.0 == "The beastmen are dominant.")
            })
            .unwrap();
        assert_eq!(
            ecs.get::<TextLayout>(sentence).unwrap().linebreak,
            LineBreak::WordBoundary
        );
        let node = ecs.get::<Node>(sentence).unwrap();
        assert_eq!(node.width, Length::points(92.0).val());
        assert_eq!(node.min_height, Length::points(89.0).val());
    }

    /// The same record's frames set "Regional Influence" condensed, within the
    /// 112 pixel panel.
    #[test]
    fn the_influence_heading_is_set_smaller_to_keep_the_panel_width() {
        let (ecs, tree) = region_panel(world(), false);
        let size = |wanted: &str| {
            let entity = tree
                .iter()
                .find(|entity| ecs.get::<Text>(**entity).is_some_and(|t| t.0 == wanted))
                .unwrap();
            format!("{:?}", ecs.get::<TextFont>(*entity).unwrap().font_size)
        };
        let of = |points| format!("{:?}", style::text_font(Length::points(points)).font_size);
        assert_eq!(size("Regional Control"), of(11.0));
        assert_eq!(size("Regional Influence"), of(10.0));
    }

    #[test]
    fn panel_lines_take_the_italic_menu_face_and_stay_inside_the_panel() {
        let (ecs, tree) = region_panel(world(), false);
        let mut lines = 0;
        for entity in tree {
            let Some(text) = ecs.get::<Text>(entity) else {
                continue;
            };
            lines += 1;
            assert!(ecs.get::<MenuLabelFace>(entity).is_some(), "{}", text.0);
            let size = if text.0 == "Regional Influence" {
                CONDENSED_HEADING_SIZE
            } else {
                PANEL_TEXT_SIZE
            };
            let LetterSpacing::Px(tracking) = *ecs.get::<LetterSpacing>(entity).unwrap() else {
                panic!("{}: spacing in pixels", text.0);
            };
            let width =
                menu_text_width_px(&text.0, size.pt()) + tracking * text.0.chars().count() as f32;
            assert!(width <= PANEL_TEXT_ROOM.pt() + 1e-3, "{}: {width}", text.0);
        }
        assert!(lines > 0);
    }

    #[test]
    fn a_long_panel_line_tightens_and_an_impossible_one_keeps_its_spacing() {
        let tracking = |text| panel_tracking(text, PANEL_TEXT_SIZE, PANEL_TEXT_ROOM);
        assert_eq!(tracking("Bastok"), PANEL_TRACKING_PX);
        let tight = tracking("Troll Mercenaries");
        assert!((text_size::NARROW_TRACKING_PX..PANEL_TRACKING_PX).contains(&tight));
        assert_eq!(tracking("The beastmen are dominant."), PANEL_TRACKING_PX);
    }

    #[test]
    fn marker_names_take_the_upright_list_face() {
        use crate::hud::typography::ProportionalFace;
        use bevy::ecs::system::RunSystemOnce;
        let mut ecs = World::new();
        ecs.run_system_once(|mut commands: Commands| {
            commands.spawn(Node::default()).with_children(|map| {
                let style = region_style(None);
                spawn_marker(map, Vec2::ZERO, "Norvallen", LabelSide::Right, style);
            });
        })
        .unwrap();
        let (font, _) = ecs
            .query_filtered::<(&TextFont, &Text), With<ProportionalFace>>()
            .single(&ecs)
            .expect("one label in the list face");
        assert_eq!(
            format!("{:?}", font.font_size),
            format!("{:?}", style::text_font(MARKER_LABEL_SIZE).font_size)
        );
    }

    #[test]
    fn conquest_beastmen_ink_reads_red_on_a_grey_blue_face() {
        let crest = crest_for(Some(ConquestControl::Beastmen)).unwrap();
        let ink = beastmen_ink(crest).to_srgba();
        assert!(ink.red > 0.4 && ink.red > 2.0 * ink.green && ink.red > 2.0 * ink.blue);
        let face = crest_frame(crest).0.to_srgba();
        assert!(face.blue > face.red && face.red > 0.4 && face.blue < 0.85);
    }

    #[test]
    fn a_region_with_no_controller_is_a_small_near_white_orb() {
        let orb = region_style(Some(ConquestControl::Neutral));
        assert!(orb.crest.is_none() && orb.round);
        assert!(orb.size < region_style(Some(ConquestControl::SanDOria)).size);
        let color = orb.color.to_srgba();
        assert!(color.red > 0.85 && color.green > 0.85 && color.blue > 0.85);
    }

    #[test]
    fn a_label_beside_a_marker_clears_its_edge() {
        for size in [ORB, CREST] {
            let clear = size.times(0.5).plus(LABEL_GAP).val();
            assert_eq!(label_margin(LabelSide::Right, size).left, clear);
            assert_eq!(label_margin(LabelSide::Left, size).right, clear);
        }
    }

    #[test]
    fn the_san_doria_and_jeuno_crest_frames_are_unchanged() {
        assert_eq!(
            crest_frame(Crest::Nation(ConquestControl::SanDOria)),
            (style::theme::DANGER, Color::BLACK.with_alpha(0.7))
        );
        assert_eq!(
            crest_frame(Crest::Jeuno),
            (Color::WHITE, style::theme::COIN_EDGE)
        );
    }

    #[test]
    fn nations_and_beastmen_carry_crests_while_neutral_stays_plain() {
        for control in [
            ConquestControl::SanDOria,
            ConquestControl::Bastok,
            ConquestControl::Windurst,
        ] {
            assert_eq!(crest_for(Some(control)), Some(Crest::Nation(control)));
        }
        assert_eq!(
            crest_for(Some(ConquestControl::Beastmen)),
            Some(Crest::ConquestBeastmen)
        );
        assert_eq!(crest_for(Some(ConquestControl::Neutral)), None);
        assert_eq!(crest_for(Some(ConquestControl::Unknown(9))), None);
        assert_eq!(crest_for(None), None);
    }

    #[test]
    fn held_keys_on_both_sides_of_an_axis_cancel() {
        let mut keys = ButtonInput::<KeyCode>::default();
        keys.press(KeyCode::Numpad6);
        keys.press(KeyCode::ArrowUp);
        assert_eq!(held_direction(&keys), Vec2::new(1.0, -1.0));
        keys.press(KeyCode::ArrowLeft);
        assert_eq!(held_direction(&keys), Vec2::new(0.0, -1.0));
    }

    #[test]
    fn a_sent_request_blanks_the_map_data_until_its_reply() {
        let Some(root) = super::super::conquest_map::install_with_localities() else {
            return;
        };
        let mut app = App::new();
        let mut scene = SceneState::default();
        // A region marker: a city keeps its nation whatever the data says.
        scene.snapshot.zone_id = Some(100);
        scene.snapshot.conquest_world = Some(world());
        scene.snapshot.conquest_points = Some(ConquestPoints {
            value: 12345,
            receipt: world().receipt,
        });
        app.insert_resource(page(CONQUEST_PAGE))
            .insert_resource(scene)
            .insert_resource(UiElementDatRoot(Some(Arc::new(root))))
            .init_resource::<ConquestMapContent>()
            .init_resource::<Assets<Image>>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<Time>()
            .add_plugins(ConquestPresentationPlugin);
        app.world_mut().spawn((
            Window {
                resolution: (1280, 720).into(),
                ..default()
            },
            PrimaryWindow,
        ));
        app.update();
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs_f32(RANKING_INTRO_SECONDS));
        app.update();
        let shows = |app: &mut App| -> (bool, bool) {
            let help = !app.world().resource::<ConquestHelp>().0.is_empty();
            let points = app
                .world_mut()
                .query::<&Text>()
                .iter(app.world())
                .any(|text| text.0 == "12345");
            (help, points)
        };
        assert_eq!(shows(&mut app), (true, true));
        app.world_mut().write_message(RegionInfoRequested);
        app.update();
        assert_eq!(shows(&mut app), (false, false), "the request waits");
        app.update();
        assert_eq!(shows(&mut app), (false, false), "and still waits");
        {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            let receipt = world().receipt + 1;
            scene.snapshot.conquest_world = Some(ConquestWorld { receipt, ..world() });
            scene.snapshot.conquest_points = Some(ConquestPoints {
                value: 12345,
                receipt,
            });
        }
        app.update();
        assert_eq!(shows(&mut app), (true, true), "equal data repaints");
    }

    #[test]
    fn the_installed_map_opens_on_the_current_zone_and_closes_cleanly() {
        let Some(root) = super::super::conquest_map::install_with_localities() else {
            return;
        };
        let mut app = App::new();
        let mut scene = SceneState::default();
        scene.snapshot.zone_id = Some(232);
        scene.snapshot.conquest_world = Some(world());
        app.insert_resource(page(CONQUEST_PAGE))
            .insert_resource(scene)
            .insert_resource(UiElementDatRoot(Some(Arc::new(root))))
            .init_resource::<ConquestMapContent>()
            .init_resource::<Assets<Image>>()
            .init_resource::<ButtonInput<KeyCode>>()
            .add_plugins(ConquestPresentationPlugin);
        app.world_mut().spawn((
            Window {
                resolution: (1280, 720).into(),
                ..default()
            },
            PrimaryWindow,
        ));
        app.init_resource::<Time>();
        let pane = crate::hud::menu::probe_covered_pane(&mut app);
        app.update();
        assert_eq!(app.world().get(pane), Some(&Visibility::Hidden));
        assert!(app.world().resource::<ConquestPresentationReady>().0);
        // The nation ranking opens first, with no help and no markers.
        assert_eq!(app.world().resource::<ConquestHelp>().0, "");
        let panel_texts = |app: &mut App| -> Vec<String> {
            app.world_mut()
                .query::<&Text>()
                .iter(app.world())
                .map(|text| text.0.clone())
                .collect()
        };
        assert!(panel_texts(&mut app).contains(&"Balance of Power".to_string()));
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs_f32(RANKING_INTRO_SECONDS));
        app.update();
        assert_eq!(
            app.world().resource::<ConquestHelp>().0,
            "This region is currently under the control of San d'Oria."
        );
        let mut map = app
            .world_mut()
            .query_filtered::<&ImageNode, With<MapNode>>();
        let sheet = map.single(app.world()).expect("one map image").color;
        assert_eq!(
            sheet,
            style::theme::REGION_SHEET_TINT.with_alpha(REGION_SHEET_ALPHA)
        );
        let mut scrim = app
            .world_mut()
            .query_filtered::<&BackgroundColor, With<Surface>>();
        // The points box is a surface too; only the map carries the scrim.
        assert!(
            scrim
                .iter(app.world())
                .any(|background| background.0 == region_sheet_scrim().0),
            "the map surface draws the scrim"
        );
        let surfaces = |app: &mut App| {
            app.world_mut()
                .query::<&Surface>()
                .iter(app.world())
                .count()
        };
        // The map and the points box. A city has no context panel.
        assert_eq!(surfaces(&mut app), 2);
        app.update();
        assert_eq!(surfaces(&mut app), 2);

        app.insert_resource(InputMode::World);
        app.update();
        assert_eq!(surfaces(&mut app), 0);
        assert_eq!(app.world().get(pane), Some(&Visibility::Inherited));
        assert_eq!(app.world().resource::<ConquestHelp>().0, "");
        assert!(app.world().resource::<ConquestView>().0.is_none());
    }
}
