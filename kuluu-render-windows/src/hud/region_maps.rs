//! The Besieged, Campaign and Colonization pages of Region Info.
//!
//! The observed reference pages are recorded in
//! `docs/slash-command-november-followup-observations.json` under
//! `region_maps`. Each page opens on its expansion map with its titled help
//! line, its markers, a map cursor and its panels. A value that has not been
//! received stays absent; it is never shown as zero.
//!
//! The map geography, marker places and names are game content. The panels,
//! emblems and the order words are Kuluu's.

use std::sync::Arc;

use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use ffxi_dat::region_markers::{RegionMarker, RegionMarkerKind};
use ffxi_dat::DatRoot;
use kuluu_snapshot::{
    BesiegedInfo, CampaignInfluence, CampaignNation, CampaignZone, ColonizationArea,
    ColonizationInfo, ConquestControl, SceneSnapshot,
};

use kuluu_render_core::components::InGameEntity;
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_ui::input_mode::{InputMode, MenuKind};
use kuluu_render_ui::ui_element_atlas::UiElementDatRoot;

use super::conquest_cursor::{MapView, MAP_SIDE};
use super::conquest_map::load_map_image;
use super::conquest_presenter::{
    held_direction, map_panel_frame, panel_text, panel_text_width, place_anchor, place_map,
    points_box_frame, region_sheet, region_sheet_scrim, sized_panel_text, spawn_crest,
    spawn_cursor, Crest, CursorNode, MapNode, PANEL_TEXT_ROOM, PANEL_TEXT_SIZE,
};
use super::gauge::{Gauge, GaugeKind, GaugePaint};
use super::layout::{HudPlace, HudRegion};
use super::menu_navigation::{MenuNavigationSet, MenuPageId, MenuRoute};
use super::region_map_markers::RegionMarkerSet;
use super::style::Length;
use super::{chrome, style};
use crate::hud::window_effect::WindowIdentity;

const POINTS_LABEL_SIZE: Length = Length::points(10.0);

/// The help lines of a Besieged page without data: entries 6 and 5 of the
/// region message table (install file 55648, `ROM/165/72.DAT`), which the
/// reference shows before an answer and after an unavailable one.
pub const AWAITING_HELP: &str = "Now obtaining information from server.";
pub const CALCULATING_HELP: &str = "Server is now calculating regional influences.";

/// The strongholds of the s2c 0x05E block in its order, each with the index
/// of its marker on the Besieged map and the zone of its base dungeon:
/// Mamook, Halvung and Arrapago Reef. The reference showed Halvung under the
/// Trolls; the other two dungeons are not observed.
const STRONGHOLDS: [(usize, &str, u16); 3] = [
    (2, "Mamool Ja Savages", 65),
    (3, "Troll Mercenaries", 62),
    (4, "Undead Swarm", 54),
];

/// The city's region on the Colonization map, and the first of the regions
/// that s2c 0x071 mode 3 gives an area word, in its order.
const ADOULIN_CITY_REGION: u16 = 1;
const ADOULIN_FIRST_AREA_REGION: u16 = 2;
/// The diameter of the dot before a stronghold's base dungeon.
const BASE_DOT: Length = Length::points(6.0);

/// The sides of a Campaign area count and influence bar, in packet order.
const CAMPAIGN_SIDES: [&str; 4] = ["San d'Oria", "Bastok", "Windurst", "Beastmen"];
/// The name entry of Jeuno, the one Campaign seat that is not a nation.
const JEUNO_SEAT_TEXT: u16 = 3;
/// The name entries of the nation seats and of the beastman strongholds, whose markers open a
/// nation panel (docs/campaign-research-20261202.md, F4), and the place in the nation words
/// where the strongholds start.
const NATION_SEAT_TEXTS: std::ops::RangeInclusive<u16> = 0..=2;
const STRONGHOLD_TEXTS: std::ops::RangeInclusive<u16> = 42..=45;
const FIRST_STRONGHOLD_NATION: usize = 3;
/// The second title line of a nation panel, in nation word order. The reference showed the first
/// five; the Yagudo panel was not visited, and the seventh word has no known name
/// (docs/w653-observations-implement-084c-w653-20261226.json).
const NATION_NAMES: [&str; 6] = [
    "San d'Oria",
    "Bastok",
    "Windurst",
    "Orcs",
    "Quadav",
    "Yagudo",
];
/// A morale or prosperity bar is full at this value.
const NATION_BAR_FULL: f32 = 100.0;
/// An area's influence bar is full at this value.
const INFLUENCE_FULL: f32 = 250.0;
const OWNER_EMBLEM: Length = Length::points(22.0);

/// Order words the reference showed for the values it was given: 1 to 3 from
/// docs/lock-bundle-4y3c-paired-observations-20261203.json A1, and 4, which
/// an idle server sends (docs/retrial-menus-level-2-survey-8d0c-w71-20261208.json).
/// Other values are unobserved and show nothing.
const STRONGHOLD_ORDERS: [&str; 5] = ["", "Advancing", "Attacking", "Retreating", "Defending"];
const AL_ZAHBI_ORDERS: [&str; 2] = ["Defend Al Zahbi", "Intercept Enemy"];

/// The coalitions in the order of s2c 0x071 mode 3, as the reference lists
/// them.
const COALITIONS: [&str; 6] = [
    "Pioneers'",
    "Peacekeepers'",
    "Couriers'",
    "Scouts'",
    "Inventors'",
    "Mummers'",
];

/// A stronghold's forces bar fills once per this many, in three tiers.
const FORCES_TIER: u8 = 100;
const BAR_WIDTH: Length = Length::points(90.0);
const BAR_HEIGHT: Length = Length::points(4.0);
/// The reference drew the Col. Rate bar red at 50% and at 100%. Its colour at other rates is
/// unobserved.
const COL_RATE_FILL: Color = style::theme::DANGER;

fn order_word(words: &[&'static str], order: u8) -> &'static str {
    words.get(usize::from(order)).copied().unwrap_or_default()
}

/// One of the three expansion maps that Region Info opens besides Conquest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RegionMap {
    Besieged,
    Campaign,
    Colonization,
}

impl RegionMap {
    /// The selector order after Conquest.
    pub const ALL: [Self; 3] = [Self::Besieged, Self::Campaign, Self::Colonization];

    pub const fn page(self) -> MenuPageId {
        match self {
            Self::Besieged => MenuPageId(2),
            Self::Campaign => MenuPageId(3),
            Self::Colonization => MenuPageId(4),
        }
    }

    pub fn from_page(page: MenuPageId) -> Option<Self> {
        Self::ALL.into_iter().find(|map| map.page() == page)
    }

    /// The selector row label, which is also the page title.
    pub const fn title(self) -> &'static str {
        match self {
            Self::Besieged => "Besieged",
            Self::Campaign => "Campaign",
            Self::Colonization => "Colonization",
        }
    }

    /// The help line for what `snapshot` holds. The reference kept Campaign's
    /// waiting line with its data drawn. Colonization had no line.
    pub fn help(self, snapshot: &SceneSnapshot) -> &'static str {
        match (self, snapshot.conquest_world.as_ref()) {
            (Self::Campaign, _) | (Self::Besieged, None) => AWAITING_HELP,
            (Self::Besieged, Some(world)) if world.besieged.is_none() => CALCULATING_HELP,
            (Self::Besieged | Self::Colonization, _) => "",
        }
    }

    /// The install file and texture name of the map geography.
    const fn texture(self) -> (u32, &'static str) {
        match self {
            Self::Besieged => (53416, "menumap m_ex3_rg"),
            Self::Campaign => (53443, "menumap m_ex4_rg"),
            Self::Colonization => (53569, "menumap m_ex5_rg"),
        }
    }

    /// The label of the points box at the lower right.
    const fn points_label(self) -> &'static str {
        match self {
            Self::Besieged => "Imperial Standing",
            Self::Campaign => "Allied Notes",
            Self::Colonization => "Bayld",
        }
    }
}

/// Present while the region map presenter is selected. The Region Info
/// provider enables the three map rows only when it is present.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegionMapsPresentationReady;

/// Loads each map texture and marker table once per install.
#[derive(Resource, Default)]
pub struct RegionMapContent {
    source: Option<Arc<DatRoot>>,
    images: Vec<(RegionMap, Option<Handle<Image>>)>,
    markers: Vec<(RegionMap, Arc<RegionMarkerSet>)>,
}

impl RegionMapContent {
    pub fn image(
        &mut self,
        map: RegionMap,
        root: Option<&Arc<DatRoot>>,
        images: &mut Assets<Image>,
    ) -> Option<Handle<Image>> {
        self.sync_source(root);
        let root = root?;
        if let Some((_, image)) = self.images.iter().find(|(entry, _)| *entry == map) {
            return image.clone();
        }
        let (file, name) = map.texture();
        let image = load_map_image(root, file, name, images);
        self.images.push((map, image.clone()));
        image
    }

    /// Empty when the install's tables cannot be read.
    fn markers(&mut self, map: RegionMap, root: Option<&Arc<DatRoot>>) -> Arc<RegionMarkerSet> {
        self.sync_source(root);
        if let Some((_, set)) = self.markers.iter().find(|(entry, _)| *entry == map) {
            return set.clone();
        }
        let Some(root) = root else {
            return Arc::default();
        };
        let set = Arc::new(RegionMarkerSet::load(root, map).unwrap_or_default());
        self.markers.push((map, set.clone()));
        set
    }

    fn sync_source(&mut self, root: Option<&Arc<DatRoot>>) {
        let same_source = match (&self.source, root) {
            (Some(old), Some(new)) => Arc::ptr_eq(old, new),
            (None, None) => true,
            _ => false,
        };
        if !same_source {
            self.source = root.cloned();
            self.images.clear();
            self.markers.clear();
        }
    }
}

/// A Region Info request (c2s 0x05A) went out.
#[derive(Message, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RegionInfoRequested;

/// The Campaign data a map view may show. A request empties the view until a
/// region table completes after it, as the reference does
/// (docs/campaign-research-20261202.md, F2).
#[derive(Resource, Debug, Default, Clone, Copy)]
pub struct CampaignView {
    cleared_at: Option<u64>,
}

impl CampaignView {
    pub fn data<'a>(&self, snapshot: &'a SceneSnapshot) -> Option<&'a CampaignInfluence> {
        snapshot.campaign.as_ref().filter(|campaign| {
            self.cleared_at
                .is_none_or(|cleared| campaign.refresh > cleared)
        })
    }
}

fn clear_campaign_view(
    mut requests: MessageReader<RegionInfoRequested>,
    scene: Option<Res<SceneState>>,
    mut view: ResMut<CampaignView>,
) {
    if requests.read().count() == 0 {
        return;
    }
    let held = scene
        .as_deref()
        .and_then(|scene| scene.snapshot.campaign.as_ref())
        .map_or(0, |campaign| campaign.refresh);
    view.cleared_at = Some(held);
}

/// The top panel of a Besieged, Campaign or Colonization map stands on the side
/// opposite the map cursor's half of the window. `cursor_x` is in viewport
/// heights, so the window is `aspect` wide.
pub(super) fn panel_region(cursor_x: f32, aspect: f32) -> HudRegion {
    if cursor_x < aspect * 0.5 {
        HudRegion::RightMenus
    } else {
        HudRegion::LeftStack
    }
}

/// What the spawned surface shows. The surface respawns when it changes.
#[derive(Clone, PartialEq)]
struct SurfaceKey {
    map: RegionMap,
    image: Option<Handle<Image>>,
    /// The marker under the cursor.
    selected: Option<usize>,
    /// Where the top panel stands.
    panel: HudRegion,
    /// None until s2c 0x05E carries the block.
    besieged: Option<BesiegedInfo>,
    /// The server answered that Besieged data is unavailable.
    unavailable: bool,
    /// None until s2c 0x071 mode 3 arrives.
    colonization: Option<ColonizationInfo>,
    /// None until a s2c 0x071 mode 2 table completes after the last request.
    campaign: Option<CampaignInfluence>,
}

#[derive(Component)]
struct Surface(SurfaceKey);

/// The open page's cursor and scroll. Empty while no page is open.
#[derive(Resource, Default)]
struct RegionView(Option<(RegionMap, MapView)>);

pub struct RegionMapsPresentationPlugin;

impl Plugin for RegionMapsPresentationPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(RegionMapsPresentationReady)
            .init_resource::<RegionMapContent>()
            .init_resource::<CampaignView>()
            .init_resource::<RegionView>()
            .add_message::<RegionInfoRequested>()
            .add_systems(
                Update,
                (clear_campaign_view, sync_surface)
                    .chain()
                    .after(MenuNavigationSet::Presentation)
                    .before(chrome::apply_panel_chrome),
            );
    }
}

/// One of the three expansion map pages is on top of the menu stack.
pub fn page_open(mode: &InputMode) -> bool {
    open_map(mode).is_some()
}

fn open_map(mode: &InputMode) -> Option<RegionMap> {
    let InputMode::Menu(stack) = mode else {
        return None;
    };
    match stack.current()?.kind {
        MenuKind::Provided {
            route: MenuRoute::RegionInfo,
            page,
        } => RegionMap::from_page(page),
        _ => None,
    }
}

#[derive(bevy::ecs::system::SystemParam)]
struct PageSources<'w, 's> {
    mode: Option<Res<'w, InputMode>>,
    scene: Option<Res<'w, SceneState>>,
    source: Option<Res<'w, UiElementDatRoot>>,
    windows: Query<'w, 's, &'static Window, With<PrimaryWindow>>,
    time: Option<Res<'w, Time>>,
    keys: Option<Res<'w, ButtonInput<KeyCode>>>,
    campaign: Res<'w, CampaignView>,
}

fn sync_surface(
    mut commands: Commands,
    sources: PageSources,
    mut content: ResMut<RegionMapContent>,
    images: Option<ResMut<Assets<Image>>>,
    mut view: ResMut<RegionView>,
    surfaces: Query<(Entity, &Surface)>,
    mut maps: Query<&mut Node, (With<MapNode>, Without<CursorNode>)>,
    mut cursors: Query<&mut Node, With<CursorNode>>,
) {
    let despawn_all = |commands: &mut Commands| {
        for (entity, _) in &surfaces {
            commands.entity(entity).despawn();
        }
    };
    let Some(map) = sources.mode.as_deref().and_then(open_map) else {
        view.0 = None;
        despawn_all(&mut commands);
        return;
    };
    let root = sources.source.as_ref().and_then(|source| source.0.clone());
    let image = images.and_then(|mut images| content.image(map, root.as_ref(), &mut images));
    let markers = content.markers(map, root.as_ref());
    let aspect = sources
        .windows
        .single()
        .ok()
        .filter(|window| window.height() > 0.0)
        .map_or(16.0 / 9.0, |window| window.width() / window.height());
    let snapshot = sources.scene.as_deref().map(|scene| &scene.snapshot);
    if view.0.as_ref().is_none_or(|(open, _)| *open != map) {
        let zone = snapshot.and_then(|snapshot| snapshot.zone_id);
        view.0 = Some((map, markers.open(map, zone, aspect)));
    }
    let Some((_, map_view)) = &mut view.0 else {
        return;
    };
    let direction = sources.keys.as_deref().map_or(Vec2::ZERO, held_direction);
    let seconds = sources.time.as_deref().map_or(0.0, Time::delta_secs);
    map_view.advance(markers.points(), direction, seconds, aspect);
    map_view.cover(aspect);

    let key = SurfaceKey {
        map,
        image,
        selected: RegionMarkerSet::selected(map_view),
        panel: panel_region(map_view.cursor_screen().x, aspect),
        besieged: snapshot
            .filter(|_| map == RegionMap::Besieged)
            .and_then(|snapshot| snapshot.conquest_world.as_ref()?.besieged),
        unavailable: map == RegionMap::Besieged
            && snapshot.is_some_and(|snapshot| {
                snapshot
                    .conquest_world
                    .as_ref()
                    .is_some_and(|world| world.besieged.is_none())
            }),
        colonization: snapshot
            .filter(|_| map == RegionMap::Colonization)
            .and_then(|snapshot| snapshot.colonization),
        campaign: snapshot
            .filter(|_| map == RegionMap::Campaign)
            .and_then(|snapshot| sources.campaign.data(snapshot).cloned()),
    };
    if !surfaces.is_empty() && surfaces.iter().all(|(_, surface)| surface.0 == key) {
        for mut node in &mut maps {
            place_map(&mut node, map_view);
        }
        for mut node in &mut cursors {
            place_anchor(&mut node, map_view.cursor.position);
        }
        return;
    }
    despawn_all(&mut commands);
    spawn_map(&mut commands, &key, &markers, map_view);
    spawn_top_panel(&mut commands, &key, &markers);
    spawn_points(&mut commands, &key);
}

/// The map sheet over its scrim, so the page covers the scene and the world
/// HUD as the Map screen does.
fn spawn_map(commands: &mut Commands, key: &SurfaceKey, markers: &RegionMarkerSet, view: &MapView) {
    let root = commands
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
            ZIndex(style::WINDOW_Z - 2),
        ))
        .with_child((
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                ..default()
            },
            region_sheet_scrim(),
        ))
        .id();
    let Some(image) = key.image.clone() else {
        return;
    };
    let mut node = Node {
        position_type: PositionType::Absolute,
        width: Val::Vh(MAP_SIDE * 100.0),
        height: Val::Vh(MAP_SIDE * 100.0),
        ..default()
    };
    place_map(&mut node, view);
    let candescence = key.besieged.map(|besieged| besieged.astral_candescence);
    commands.entity(root).with_children(|root| {
        root.spawn((MapNode, region_sheet(image), node))
            .with_children(|map| {
                markers.spawn(
                    map,
                    key.map,
                    key.selected,
                    candescence,
                    key.unavailable,
                    key.campaign.as_ref(),
                );
                spawn_cursor(map, view.cursor.position, key.selected.is_some());
            });
    });
}

fn line(panel: &mut ChildSpawnerCommands, text: impl Into<String>, color: Color, indent: bool) {
    line_in(panel, text, color, indent, PANEL_TEXT_ROOM);
}

/// [`line`] for a line that has `room` of the panel's width.
fn line_in(
    panel: &mut ChildSpawnerCommands,
    text: impl Into<String>,
    color: Color,
    indent: bool,
    room: Length,
) {
    let (margin, room) = if indent {
        (
            UiRect::left(style::space::GUTTER.val()),
            Length::points(room.pt() - style::space::GUTTER.pt()),
        )
    } else {
        (UiRect::ZERO, room)
    };
    panel.spawn(sized_panel_text(
        text,
        color,
        PANEL_TEXT_SIZE,
        room,
        Node {
            margin,
            ..default()
        },
    ));
}

/// The panel over the map for the marker under the cursor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TopPanel {
    /// Al Zahbi's orders and the three forces.
    Overview,
    /// The stronghold at this place in the s2c 0x05E block.
    Stronghold(usize),
    CoalitionRank,
    /// The Colonization area at this place in s2c 0x071 mode 3.
    ColonizationArea(usize),
    /// The Campaign area counts of each side.
    ControlledAreas,
    /// The Campaign area at this place in s2c 0x071 mode 2.
    CampaignArea(usize),
    /// The nation or beastman force at this place in the nation words.
    Nation(usize),
}

fn nation_index(text_id: u16) -> Option<usize> {
    if NATION_SEAT_TEXTS.contains(&text_id) {
        Some(usize::from(text_id))
    } else if STRONGHOLD_TEXTS.contains(&text_id) {
        Some(FIRST_STRONGHOLD_NATION + usize::from(text_id - STRONGHOLD_TEXTS.start()))
    } else {
        None
    }
}

fn top_panel(
    map: RegionMap,
    selected: Option<usize>,
    marker: Option<&RegionMarker>,
) -> Option<TopPanel> {
    match map {
        RegionMap::Besieged => Some(
            selected
                .and_then(|selected| STRONGHOLDS.iter().position(|(at, ..)| *at == selected))
                .map_or(TopPanel::Overview, TopPanel::Stronghold),
        ),
        RegionMap::Colonization => {
            let region = marker?.region;
            if region == ADOULIN_CITY_REGION {
                Some(TopPanel::CoalitionRank)
            } else {
                let area = region.checked_sub(ADOULIN_FIRST_AREA_REGION)?;
                Some(TopPanel::ColonizationArea(usize::from(area)))
            }
        }
        // The pinned selector's rule (docs/campaign-research-20261202.md, F4).
        RegionMap::Campaign => match marker {
            None => Some(TopPanel::ControlledAreas),
            Some(marker) => match marker.kind {
                RegionMarkerKind::Zone => Some(TopPanel::CampaignArea(usize::from(marker.area))),
                RegionMarkerKind::Seat if marker.text_id == JEUNO_SEAT_TEXT => {
                    Some(TopPanel::ControlledAreas)
                }
                RegionMarkerKind::Front => Some(TopPanel::ControlledAreas),
                RegionMarkerKind::Seat | RegionMarkerKind::Stronghold => {
                    nation_index(marker.text_id).map(TopPanel::Nation)
                }
                RegionMarkerKind::Territory => None,
            },
        },
    }
}

fn spawn_top_panel(commands: &mut Commands, key: &SurfaceKey, markers: &RegionMarkerSet) {
    let marker = key.selected.and_then(|selected| markers.marker(selected));
    let Some(kind) = top_panel(key.map, key.selected, marker) else {
        return;
    };
    match kind {
        // The reference draws no overview panel for unavailable data.
        TopPanel::Overview if key.unavailable => {}
        TopPanel::Overview => spawn_panel(commands, key, |panel| {
            overview_rows(panel, key.besieged);
        }),
        TopPanel::Stronghold(index) => spawn_panel(commands, key, |panel| {
            stronghold_rows(panel, index, key.besieged, markers);
        }),
        TopPanel::CoalitionRank => {
            if let Some(data) = key.colonization {
                spawn_panel(commands, key, |panel| rank_rows(panel, data));
            }
        }
        TopPanel::ColonizationArea(index) => {
            let area = key
                .colonization
                .and_then(|data| data.areas.get(index).copied());
            if let Some(area) = area {
                spawn_panel(commands, key, |panel| area_rows(panel, area));
            }
        }
        TopPanel::ControlledAreas => {
            if let Some(data) = &key.campaign {
                spawn_panel(commands, key, |panel| {
                    controlled_rows(panel, data.controlled);
                });
            }
        }
        TopPanel::Nation(index) => {
            let nation = key
                .campaign
                .as_ref()
                .and_then(|data| data.nations.get(index).copied());
            if let Some(nation) = nation {
                spawn_panel(commands, key, |panel| nation_rows(panel, index, nation));
            }
        }
        TopPanel::CampaignArea(index) => {
            let zone = key
                .campaign
                .as_ref()
                .and_then(|data| *data.zones.get(index)?);
            if let Some(zone) = zone {
                spawn_panel(commands, key, |panel| campaign_area_rows(panel, zone));
            }
        }
    }
}

fn spawn_panel(
    commands: &mut Commands,
    key: &SurfaceKey,
    rows: impl FnOnce(&mut ChildSpawnerCommands),
) {
    commands
        .spawn((
            WindowIdentity::numbered("region-panel", key.map as u64),
            Surface(key.clone()),
            map_panel_frame(HudPlace::at(key.panel)),
        ))
        .with_children(rows);
}

/// A label with its value against the right edge.
fn pair_row(
    panel: &mut ChildSpawnerCommands,
    label: impl Into<String>,
    value: impl Into<String>,
    indent: bool,
) {
    let value = value.into();
    let label_room = Length::points(
        PANEL_TEXT_ROOM.pt() - style::space::GUTTER.pt() - panel_text_width(&value).pt(),
    );
    panel
        .spawn(Node {
            justify_content: JustifyContent::SpaceBetween,
            column_gap: style::space::GUTTER.val(),
            ..default()
        })
        .with_children(|row| {
            line_in(row, label, style::theme::TEXT, indent, label_room);
            line(row, value, style::theme::TEXT, false);
        });
}

fn overview_rows(panel: &mut ChildSpawnerCommands, data: Option<BesiegedInfo>) {
    let title = style::theme::TITLE;
    let text = style::theme::TEXT;
    line(panel, "Orders:", title, false);
    if let Some(data) = data {
        let orders = order_word(&AL_ZAHBI_ORDERS, data.al_zahbi_orders);
        line(panel, orders, text, true);
    }
    line(panel, "Battle Status:", title, false);
    let Some(data) = data else {
        return;
    };
    for ((_, name, _), force) in STRONGHOLDS.iter().zip(&data.strongholds) {
        line(panel, *name, text, false);
        line(
            panel,
            format!(
                "Lv {} {}",
                force.overview_level,
                order_word(&STRONGHOLD_ORDERS, force.overview_orders)
            ),
            text,
            true,
        );
    }
}

fn stronghold_rows(
    panel: &mut ChildSpawnerCommands,
    index: usize,
    data: Option<BesiegedInfo>,
    markers: &RegionMarkerSet,
) {
    let text = style::theme::TEXT;
    let (_, faction, zone) = STRONGHOLDS[index];
    line(panel, "Enemy Base", style::theme::TITLE, false);
    panel
        .spawn(Node {
            align_items: AlignItems::Center,
            column_gap: style::space::GUTTER.val(),
            ..default()
        })
        .with_children(|row| {
            row.spawn((
                Node {
                    width: BASE_DOT.val(),
                    height: BASE_DOT.val(),
                    border_radius: BorderRadius::MAX,
                    ..default()
                },
                BackgroundColor(text),
            ));
            line(
                row,
                markers.zone_name(zone).unwrap_or_default(),
                text,
                false,
            );
        });
    let Some(data) = data else {
        return;
    };
    let force = data.strongholds[index];
    line(panel, "Enemy Forces", text, false);
    panel
        .spawn(Node {
            align_items: AlignItems::Center,
            justify_content: JustifyContent::SpaceBetween,
            column_gap: style::space::GUTTER.val(),
            ..default()
        })
        .with_children(|row| {
            spawn_forces_bar(row, force.forces);
            line(row, force.forces.to_string(), text, false);
        });
    line(panel, faction, text, false);
    line(panel, format!("Lv {}", force.level), text, false);
    line(
        panel,
        order_word(&STRONGHOLD_ORDERS, force.orders),
        text,
        false,
    );
    panel.spawn(Node {
        height: style::space::MARGIN.val(),
        ..default()
    });
    pair_row(panel, "Archaic Mirrors", force.counts[0].to_string(), false);
    pair_row(panel, "Prisoners", force.counts[1].to_string(), false);
}

fn spawn_forces_bar(panel: &mut ChildSpawnerCommands, forces: u8) {
    let (fill, under) = match forces / FORCES_TIER {
        0 => (style::theme::GOOD, empty_bar()),
        1 => (style::theme::WARN, style::theme::GOOD),
        _ => (style::theme::DANGER, style::theme::WARN),
    };
    let share = f32::from(forces % FORCES_TIER) / f32::from(FORCES_TIER);
    spawn_bar(panel, share, fill, under);
}

fn empty_bar() -> Color {
    Color::BLACK.with_alpha(0.6)
}

fn spawn_bar(panel: &mut ChildSpawnerCommands, share: f32, fill: Color, under: Color) {
    panel
        .spawn((
            Node {
                width: BAR_WIDTH.val(),
                height: BAR_HEIGHT.val(),
                ..default()
            },
            BackgroundColor(under),
        ))
        .with_child((
            Node {
                width: Val::Percent(share.clamp(0.0, 1.0) * 100.0),
                height: Val::Percent(100.0),
                ..default()
            },
            BackgroundColor(fill),
        ));
}

fn rank_rows(panel: &mut ChildSpawnerCommands, data: ColonizationInfo) {
    line(panel, "Coalition Rank", style::theme::TITLE, false);
    for (name, rank) in COALITIONS.iter().zip(data.coalition_ranks) {
        pair_row(panel, *name, format!(": {rank}"), true);
    }
}

fn area_rows(panel: &mut ChildSpawnerCommands, area: ColonizationArea) {
    pair_row(panel, "Col. Rate", format!("{}%", area.rate), false);
    spawn_bar(
        panel,
        f32::from(area.rate) / 100.0,
        COL_RATE_FILL,
        empty_bar(),
    );
    pair_row(
        panel,
        "Bivouacs",
        format!("{}/{}", area.bivouacs, area.bivouacs_max),
        false,
    );
}

fn controlled_rows(panel: &mut ChildSpawnerCommands, controlled: [u8; 4]) {
    line(panel, "Controlled Areas", style::theme::TITLE, false);
    for (side, count) in CAMPAIGN_SIDES.iter().zip(controlled) {
        pair_row(panel, *side, count.to_string(), false);
    }
}

fn campaign_owner(owner: u8) -> Option<ConquestControl> {
    match owner {
        1 => Some(ConquestControl::SanDOria),
        2 => Some(ConquestControl::Bastok),
        3 => Some(ConquestControl::Windurst),
        4 => Some(ConquestControl::Beastmen),
        _ => None,
    }
}

fn campaign_area_rows(panel: &mut ChildSpawnerCommands, zone: CampaignZone) {
    if let Some(owner) = campaign_owner(zone.owner) {
        panel
            .spawn(Node {
                justify_content: JustifyContent::Center,
                ..default()
            })
            .with_children(|row| spawn_crest(row, OWNER_EMBLEM, Crest::Nation(owner)));
    }
    let of = |value: u16, max: u16| format!("{value}/{max}");
    pair_row(
        panel,
        "Fortifications",
        of(zone.fortifications, zone.fortifications_max),
        false,
    );
    pair_row(
        panel,
        "Resources",
        of(zone.resources, zone.resources_max),
        false,
    );
    line(panel, "Influence", style::theme::TITLE, false);
    for (side, influence) in CAMPAIGN_SIDES.iter().zip(zone.influence) {
        panel
            .spawn(Node {
                align_items: AlignItems::Center,
                justify_content: JustifyContent::SpaceBetween,
                column_gap: style::space::GUTTER.val(),
                ..default()
            })
            .with_children(|row| {
                line(row, *side, style::theme::TEXT, false);
                spawn_bar(
                    row,
                    f32::from(influence) / INFLUENCE_FULL,
                    style::theme::GOOD,
                    empty_bar(),
                );
            });
    }
}

fn nation_control(index: usize) -> ConquestControl {
    match index {
        0 => ConquestControl::SanDOria,
        1 => ConquestControl::Bastok,
        2 => ConquestControl::Windurst,
        _ => ConquestControl::Beastmen,
    }
}

/// The nation panel: its emblem and two title lines, the reconnaissance level and the morale and
/// prosperity bars.
fn nation_rows(panel: &mut ChildSpawnerCommands, index: usize, nation: CampaignNation) {
    let text = style::theme::TEXT;
    let title = style::theme::TITLE;
    let side = if index < FIRST_STRONGHOLD_NATION {
        "Allied Forces"
    } else {
        "Beastmen"
    };
    panel
        .spawn(Node {
            align_items: AlignItems::Center,
            column_gap: style::space::GUTTER.val(),
            ..default()
        })
        .with_children(|row| {
            spawn_crest(row, OWNER_EMBLEM, Crest::Nation(nation_control(index)));
            row.spawn(Node {
                flex_direction: FlexDirection::Column,
                ..default()
            })
            .with_children(|lines| {
                let room = Length::points(
                    PANEL_TEXT_ROOM.pt() - OWNER_EMBLEM.pt() - style::space::GUTTER.pt(),
                );
                line_in(lines, side, title, false, room);
                let name = NATION_NAMES.get(index).copied().unwrap_or_default();
                line_in(lines, name, title, false, room);
            });
        });
    line(panel, "Reconnaissance:", title, false);
    panel
        .spawn(Node {
            justify_content: JustifyContent::FlexEnd,
            ..default()
        })
        .with_children(|row| {
            line(row, format!("Lv {}", nation.reconnaissance), text, false);
        });
    for (label, value) in [
        ("Morale:", nation.morale),
        ("Prosperity:", nation.prosperity),
    ] {
        line(panel, label, title, false);
        panel
            .spawn(Node {
                justify_content: JustifyContent::FlexEnd,
                ..default()
            })
            .with_children(|row| {
                let percent = (f32::from(value) / NATION_BAR_FULL).min(1.0) * 100.0;
                Gauge::new(GaugeKind::Hp, 1.0, percent)
                    .paint(GaugePaint::Tinted {
                        fill: style::theme::DANGER,
                    })
                    .spawn(row);
            });
    }
}

fn spawn_points(commands: &mut Commands, key: &SurfaceKey) {
    let label = key.map.points_label();
    let value = match key.map {
        RegionMap::Besieged => key.besieged.map(|data| data.imperial_standing.to_string()),
        RegionMap::Colonization => key.colonization.map(|data| data.bayld.to_string()),
        RegionMap::Campaign => key
            .campaign
            .as_ref()
            .map(|data| data.allied_notes.to_string()),
    };
    // The reference opens the Imperial Standing and Allied Notes boxes only
    // once data arrived.
    if key.map != RegionMap::Colonization && value.is_none() {
        return;
    }
    commands
        .spawn((
            WindowIdentity::numbered("region-points", key.map as u64),
            Surface(key.clone()),
            points_box_frame(),
        ))
        .with_children(|panel| {
            // One size below the panel text keeps "Imperial Standing" on one
            // line inside the party-width column, as on the reference.
            panel.spawn(sized_panel_text(
                label,
                style::theme::TITLE,
                POINTS_LABEL_SIZE,
                PANEL_TEXT_ROOM,
                Node::default(),
            ));
            if let Some(value) = value {
                panel.spawn(panel_text(
                    value,
                    style::theme::TEXT,
                    Node {
                        align_self: AlignSelf::End,
                        ..default()
                    },
                ));
            }
        });
}

#[cfg(test)]
mod tests {
    use super::super::region_map_markers::{BattleMark, HeroismGauge};
    use super::*;
    use ffxi_dat::conquest_regions::LabelSide;
    use ffxi_dat::region_markers::{RegionMarker, RegionMarkerKind};
    use kuluu_render_ui::input_mode::MenuStack;
    use kuluu_snapshot::{BesiegedStronghold, CampaignZone, ConquestControl, ConquestWorld};

    fn page(page: MenuPageId) -> InputMode {
        InputMode::Menu(MenuStack::direct(MenuKind::Provided {
            route: MenuRoute::RegionInfo,
            page,
        }))
    }

    fn texts(app: &mut App) -> Vec<String> {
        app.world_mut()
            .query::<&Text>()
            .iter(app.world())
            .map(|text| text.0.clone())
            .collect()
    }

    fn surfaces(app: &mut App) -> usize {
        app.world_mut()
            .query::<&Surface>()
            .iter(app.world())
            .count()
    }

    #[test]
    fn pages_are_distinct_from_conquest_and_the_selector() {
        use super::super::conquest_map::CONQUEST_PAGE;
        assert_eq!(RegionMap::from_page(CONQUEST_PAGE), None);
        assert_eq!(RegionMap::from_page(MenuPageId::ROOT), None);
        for map in RegionMap::ALL {
            assert_eq!(RegionMap::from_page(map.page()), Some(map));
            assert_eq!(open_map(&page(map.page())), Some(map));
            assert!(page_open(&page(map.page())));
        }
        assert!(!page_open(&page(MenuPageId::ROOT)));
        // The Map screen is not a Region Info page.
        let mut map_screen = MenuStack::root();
        map_screen.push(MenuKind::Map);
        assert!(!page_open(&InputMode::Menu(map_screen)));
        assert_eq!(open_map(&page(CONQUEST_PAGE)), None);
        assert_eq!(open_map(&InputMode::World), None);
    }

    fn sorted_texts(app: &mut App) -> Vec<String> {
        let mut shown = texts(app);
        shown.sort();
        shown
    }

    fn besieged_world(besieged: Option<BesiegedInfo>) -> ConquestWorld {
        ConquestWorld {
            ranks: [1; 3],
            controls: [ConquestControl::Neutral; 19],
            influence: [0; 19],
            current_shares: [0; 4],
            tally_days: 0,
            receipt: 1,
            besieged,
        }
    }

    #[test]
    fn each_page_shows_its_labels_without_values_until_data_arrives() {
        let mut app = App::new();
        app.insert_resource(page(RegionMap::Besieged.page()))
            .add_plugins(RegionMapsPresentationPlugin);
        let pane = crate::hud::menu::probe_covered_pane(&mut app);
        app.update();
        assert_eq!(app.world().get(pane), Some(&Visibility::Hidden));
        assert_eq!(sorted_texts(&mut app), ["Battle Status:", "Orders:"]);
        // The map layer and the context panel.
        assert_eq!(surfaces(&mut app), 2);
        app.update();
        assert_eq!(surfaces(&mut app), 2);

        // The Allied Notes box waits for data.
        app.insert_resource(page(RegionMap::Campaign.page()));
        app.update();
        assert!(texts(&mut app).is_empty(), "{:?}", texts(&mut app));

        app.insert_resource(page(RegionMap::Colonization.page()));
        app.update();
        assert_eq!(texts(&mut app), ["Bayld"]);
        assert_eq!(app.world().get(pane), Some(&Visibility::Hidden));

        app.insert_resource(InputMode::World);
        app.update();
        assert_eq!(surfaces(&mut app), 0);
        assert_eq!(app.world().get(pane), Some(&Visibility::Inherited));
    }

    #[test]
    fn besieged_data_fills_the_orders_the_forces_and_the_imperial_box() {
        let mut app = App::new();
        app.add_plugins(RegionMapsPresentationPlugin)
            .init_resource::<SceneState>()
            .insert_resource(page(RegionMap::Besieged.page()));
        app.update();
        assert!(!texts(&mut app).contains(&"Imperial Standing".into()));

        let force = |overview_level, overview_orders| BesiegedStronghold {
            overview_level,
            overview_orders,
            ..Default::default()
        };
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .conquest_world = Some(besieged_world(Some(BesiegedInfo {
            al_zahbi_orders: 1,
            astral_candescence: 1,
            strongholds: [force(5, 1), force(7, 2), force(12, 3)],
            imperial_standing: 4321,
        })));
        app.update();
        let shown = texts(&mut app);
        for text in [
            "Intercept Enemy",
            "Mamool Ja Savages",
            "Lv 5 Advancing",
            "Troll Mercenaries",
            "Lv 7 Attacking",
            "Undead Swarm",
            "Lv 12 Retreating",
            "Imperial Standing",
            "4321",
        ] {
            assert!(shown.iter().any(|shown| shown == text), "{text}: {shown:?}");
        }
    }

    #[test]
    fn unavailable_besieged_data_opens_no_overview_panel() {
        let mut app = App::new();
        app.add_plugins(RegionMapsPresentationPlugin)
            .init_resource::<SceneState>()
            .insert_resource(page(RegionMap::Besieged.page()));
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .conquest_world = Some(besieged_world(None));
        app.update();
        assert!(texts(&mut app).is_empty(), "{:?}", texts(&mut app));
        // The map layer only.
        assert_eq!(surfaces(&mut app), 1);

        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .conquest_world = Some(besieged_world(Some(BesiegedInfo::default())));
        app.update();
        let shown = texts(&mut app);
        assert!(
            shown.iter().any(|text| text == "Battle Status:"),
            "{shown:?}"
        );
    }

    #[test]
    fn colonization_data_fills_the_ranks_and_bayld() {
        let mut app = App::new();
        app.add_plugins(RegionMapsPresentationPlugin)
            .init_resource::<SceneState>()
            .insert_resource(page(RegionMap::Colonization.page()));
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .colonization = Some(ColonizationInfo {
            coalition_ranks: [2, 3, 4, 5, 6, 7],
            bayld: 123_456,
            ..Default::default()
        });
        install_markers(&mut app, RegionMap::Colonization, colonization_markers());
        app.update();
        let shown = texts(&mut app);
        for text in [
            "Coalition Rank",
            "Pioneers'",
            ": 2",
            "Mummers'",
            ": 7",
            "Bayld",
            "123456",
        ] {
            assert!(shown.iter().any(|shown| shown == text), "{text}: {shown:?}");
        }
    }

    fn marker(
        region: u16,
        zone: Option<u16>,
        at: f32,
        kind: RegionMarkerKind,
        name: &str,
    ) -> (RegionMarker, String) {
        let marker = RegionMarker {
            region,
            zone,
            text_id: 0,
            zone_name: false,
            map_x: at,
            map_y: at,
            label_side: LabelSide::Above,
            kind,
            sprite: 0,
            area: 0,
            used: true,
        };
        (marker, name.to_owned())
    }

    /// The city, one area and one zone of that area.
    fn colonization_markers() -> Vec<(RegionMarker, String)> {
        vec![
            marker(1, None, 0.5, RegionMarkerKind::Seat, "City"),
            marker(2, None, 0.2, RegionMarkerKind::Territory, "Area"),
            marker(2, Some(260), 0.8, RegionMarkerKind::Zone, "Zone"),
        ]
    }

    /// Gives `map` an image. The markers are drawn on the image, and it needs
    /// an install, so the stub root holds only empty file tables.
    fn install_map_image(app: &mut App, map: RegionMap) {
        let path = std::env::temp_dir().join(format!("kuluu-region-map-{}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        std::fs::write(path.join("VTABLE.DAT"), [1]).unwrap();
        std::fs::write(path.join("FTABLE.DAT"), [0, 0]).unwrap();
        let root = Arc::new(DatRoot::open(&path).unwrap().with_overlays(Vec::new()));
        let mut content = app.world_mut().resource_mut::<RegionMapContent>();
        content.sync_source(Some(&root));
        content.images.push((map, Some(Handle::default())));
        app.insert_resource(UiElementDatRoot(Some(root)))
            .init_resource::<Assets<Image>>();
    }

    fn install_markers(app: &mut App, map: RegionMap, markers: Vec<(RegionMarker, String)>) {
        app.world_mut()
            .resource_mut::<RegionMapContent>()
            .markers
            .push((map, Arc::new(RegionMarkerSet::new(markers))));
    }

    /// Moves the open page's cursor to `at` on the map's diagonal.
    fn select(app: &mut App, map: RegionMap, at: f32) {
        let set = app
            .world()
            .resource::<RegionMapContent>()
            .markers
            .iter()
            .find(|(entry, _)| *entry == map)
            .expect("installed markers")
            .1
            .clone();
        app.world_mut()
            .resource_mut::<RegionView>()
            .0
            .as_mut()
            .expect("an open page")
            .1
            .cursor
            .move_to(set.points(), Vec2::splat(at));
        app.update();
    }

    fn assert_shows(app: &mut App, wanted: &[&str], unwanted: &[&str]) {
        let shown = texts(app);
        for text in wanted {
            assert!(shown.iter().any(|shown| shown == text), "{text}: {shown:?}");
        }
        for text in unwanted {
            assert!(
                !shown.iter().any(|shown| shown == text),
                "{text}: {shown:?}"
            );
        }
    }

    #[test]
    fn a_coalition_name_tightens_to_keep_its_rank_inside_the_panel() {
        use crate::hud::typography::MenuLabelFace;
        use bevy::ecs::system::RunSystemOnce;
        use bevy::text::LetterSpacing;
        use kuluu_render_ui::ui_font::menu_text_width_px;
        let mut ecs = World::new();
        ecs.run_system_once(|mut commands: Commands| {
            commands
                .spawn(Node::default())
                .with_children(|panel| pair_row(panel, "Peacekeepers'", ": 1", true));
        })
        .unwrap();
        let width: f32 = ecs
            .query_filtered::<(&Text, &LetterSpacing), With<MenuLabelFace>>()
            .iter(&ecs)
            .map(|(text, spacing)| {
                let LetterSpacing::Px(tracking) = *spacing else {
                    panic!("{}: spacing in pixels", text.0);
                };
                menu_text_width_px(&text.0, PANEL_TEXT_SIZE.pt())
                    + tracking * text.0.chars().count() as f32
            })
            .sum();
        // The indent and the gap take the rest of the panel.
        let gaps = 2.0 * style::space::GUTTER.pt();
        assert!(width + gaps <= PANEL_TEXT_ROOM.pt() + 1e-3, "{width}");
    }

    #[test]
    fn each_marker_kind_opens_its_panel() {
        let at = |map, index, region, kind| {
            let (marker, _) = marker(region, None, 0.5, kind, "");
            top_panel(map, Some(index), Some(&marker))
        };
        use RegionMap::{Besieged, Colonization};
        use RegionMarkerKind::{Seat, Territory, Zone};
        assert_eq!(top_panel(Colonization, None, None), None);
        assert_eq!(at(Colonization, 0, 1, Seat), Some(TopPanel::CoalitionRank));
        assert_eq!(at(Colonization, 9, 1, Zone), Some(TopPanel::CoalitionRank));
        assert_eq!(
            at(Colonization, 1, 2, Territory),
            Some(TopPanel::ColonizationArea(0))
        );
        assert_eq!(
            at(Colonization, 12, 3, Zone),
            Some(TopPanel::ColonizationArea(1))
        );
        assert_eq!(
            at(Colonization, 8, 9, Territory),
            Some(TopPanel::ColonizationArea(7))
        );
        assert_eq!(top_panel(Besieged, None, None), Some(TopPanel::Overview));
        assert_eq!(
            at(Besieged, 3, 27, Territory),
            Some(TopPanel::Stronghold(1))
        );
        assert_eq!(at(Besieged, 1, 25, Territory), Some(TopPanel::Overview));
    }

    #[test]
    fn the_colonization_panel_follows_the_marker() {
        let mut app = App::new();
        app.add_plugins(RegionMapsPresentationPlugin)
            .init_resource::<SceneState>()
            .insert_resource(page(RegionMap::Colonization.page()));
        let mut data = ColonizationInfo::default();
        data.areas[0].bivouacs_max = 3;
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .colonization = Some(data);
        install_markers(&mut app, RegionMap::Colonization, colonization_markers());
        app.update();
        assert_shows(&mut app, &["Coalition Rank"], &["Col. Rate"]);

        select(&mut app, RegionMap::Colonization, 0.2);
        assert_shows(
            &mut app,
            &["Col. Rate", "0%", "Bivouacs", "0/3"],
            &["Coalition Rank"],
        );

        select(&mut app, RegionMap::Colonization, 0.65);
        assert_shows(&mut app, &["Bayld"], &["Coalition Rank", "Col. Rate"]);
    }

    #[test]
    fn the_colonization_rate_bar_is_red_at_the_observed_rates() {
        let mut app = App::new();
        app.add_plugins(RegionMapsPresentationPlugin)
            .init_resource::<SceneState>()
            .insert_resource(page(RegionMap::Colonization.page()));
        install_markers(&mut app, RegionMap::Colonization, colonization_markers());
        for rate in [50, 100] {
            let mut data = ColonizationInfo::default();
            data.areas[0].rate = rate;
            app.world_mut()
                .resource_mut::<SceneState>()
                .snapshot
                .colonization = Some(data);
            app.update();
            select(&mut app, RegionMap::Colonization, 0.2);
            let world = app.world_mut();
            let fills: Vec<Color> = world
                .query::<(&Node, &Children)>()
                .iter(world)
                .filter(|(node, _)| node.width == BAR_WIDTH.val())
                .flat_map(|(_, children)| children.iter())
                .collect::<Vec<_>>()
                .into_iter()
                .map(|fill| world.get::<BackgroundColor>(fill).expect("a fill").0)
                .collect();
            assert_eq!(fills, [COL_RATE_FILL], "{rate}%");
        }
    }

    #[test]
    fn a_stronghold_shows_its_base_forces_faction_and_counts() {
        let mut app = App::new();
        app.add_plugins(RegionMapsPresentationPlugin)
            .init_resource::<SceneState>()
            .insert_resource(page(RegionMap::Besieged.page()));
        let halvung = BesiegedStronghold {
            orders: 2,
            forces: 120,
            level: 7,
            counts: [5, 8],
            ..Default::default()
        };
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .conquest_world = Some(besieged_world(Some(BesiegedInfo {
            strongholds: [Default::default(), halvung, Default::default()],
            ..Default::default()
        })));
        let territory =
            |region, at, name| marker(region, None, at, RegionMarkerKind::Territory, name);
        install_markers(
            &mut app,
            RegionMap::Besieged,
            vec![
                territory(24, 0.1, "Empire"),
                territory(25, 0.2, "West"),
                territory(26, 0.3, "Mamook Territory"),
                territory(27, 0.5, "Halvung Territory"),
                territory(28, 0.7, "Arrapago Territory"),
                marker(27, Some(62), 0.9, RegionMarkerKind::Zone, "Halvung"),
            ],
        );
        app.update();
        select(&mut app, RegionMap::Besieged, 0.5);
        assert_shows(
            &mut app,
            &[
                "Enemy Base",
                "Halvung",
                "Enemy Forces",
                "120",
                "Troll Mercenaries",
                "Lv 7",
                "Attacking",
                "Archaic Mirrors",
                "5",
                "Prisoners",
                "8",
            ],
            &["Forces: 120", "Orders: Attacking"],
        );
    }

    /// Three nation seats, Jeuno, a stronghold, one area and a front.
    fn campaign_markers() -> Vec<(RegionMarker, String)> {
        let seat = |text_id, at| {
            let (mut entry, name) = marker(30, None, at, RegionMarkerKind::Seat, "Seat");
            entry.text_id = text_id;
            (entry, name)
        };
        let (mut area, name) = marker(0, Some(81), 0.8, RegionMarkerKind::Zone, "Area");
        area.area = 1;
        let (mut stronghold, stronghold_name) =
            marker(30, None, 0.6, RegionMarkerKind::Stronghold, "Stronghold");
        stronghold.text_id = 43;
        vec![
            seat(0, 0.1),
            seat(1, 0.2),
            seat(2, 0.3),
            seat(3, 0.5),
            (stronghold, stronghold_name),
            (area, name),
            marker(35, None, 0.9, RegionMarkerKind::Front, "Front"),
        ]
    }

    fn campaign_data() -> CampaignInfluence {
        let mut data = CampaignInfluence {
            allied_notes: 12345,
            controlled: [7, 6, 5, 8],
            refresh: 1,
            ..Default::default()
        };
        data.nations[0] = kuluu_snapshot::CampaignNation {
            reconnaissance: 1,
            morale: 30,
            prosperity: 25,
        };
        data.nations[4].reconnaissance = 3;
        data.zones[1] = Some(CampaignZone {
            battle: false,
            owner: 2,
            fortifications: 210,
            fortifications_max: 400,
            resources: 105,
            resources_max: 500,
            heroism: 64,
            influence: [40, 30, 20, 10],
        });
        data
    }

    fn gauges(app: &mut App) -> usize {
        app.world_mut()
            .query::<&HeroismGauge>()
            .iter(app.world())
            .count()
    }

    #[test]
    fn each_campaign_marker_kind_opens_its_panel() {
        let at = |marker: (RegionMarker, String)| {
            top_panel(RegionMap::Campaign, Some(0), Some(&marker.0))
        };
        let mut markers = campaign_markers().into_iter();
        let mut next = || at(markers.next().expect("a marker"));
        // The three nation seats, then Jeuno.
        assert_eq!(
            [next(), next(), next()],
            [0, 1, 2].map(|index| Some(TopPanel::Nation(index)))
        );
        assert_eq!(next(), Some(TopPanel::ControlledAreas));
        assert_eq!(next(), Some(TopPanel::Nation(4)));
        assert_eq!(next(), Some(TopPanel::CampaignArea(1)));
        assert_eq!(next(), Some(TopPanel::ControlledAreas));
        assert_eq!(
            top_panel(RegionMap::Campaign, None, None),
            Some(TopPanel::ControlledAreas)
        );
    }

    #[test]
    fn campaign_data_fills_the_counts_the_notes_and_the_area_panel() {
        let mut app = App::new();
        app.add_plugins(RegionMapsPresentationPlugin)
            .init_resource::<SceneState>()
            .insert_resource(page(RegionMap::Campaign.page()));
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .campaign = Some(campaign_data());
        install_map_image(&mut app, RegionMap::Campaign);
        install_markers(&mut app, RegionMap::Campaign, campaign_markers());
        app.update();
        assert_shows(
            &mut app,
            &[
                "Controlled Areas",
                "San d'Oria",
                "7",
                "Bastok",
                "6",
                "Windurst",
                "5",
                "Beastmen",
                "8",
                "Allied Notes",
                "12345",
            ],
            &["Fortifications"],
        );
        assert_eq!(gauges(&mut app), 0);

        select(&mut app, RegionMap::Campaign, 0.8);
        assert_shows(
            &mut app,
            &[
                "Fortifications",
                "210/400",
                "Resources",
                "105/500",
                "Influence",
                "San d'Oria",
                "Bastok",
                "Windurst",
                "Beastmen",
                "Allied Notes",
            ],
            &["Controlled Areas"],
        );
        assert_eq!(gauges(&mut app), 1);

        // A nation seat: its panel takes the place of the counts.
        select(&mut app, RegionMap::Campaign, 0.1);
        assert_shows(
            &mut app,
            &[
                "Allied Forces",
                "San d'Oria",
                "Reconnaissance:",
                "Lv 1",
                "Morale:",
                "Prosperity:",
                "Allied Notes",
            ],
            &["Controlled Areas", "Fortifications"],
        );
        assert_eq!(gauges(&mut app), 0);

        select(&mut app, RegionMap::Campaign, 0.6);
        assert_shows(
            &mut app,
            &["Beastmen", "Quadav", "Lv 3", "Allied Notes"],
            &["Controlled Areas", "Allied Forces"],
        );
    }

    #[test]
    fn a_campaign_area_in_battle_takes_the_sword_mark() {
        let marks = |battle| {
            let mut app = App::new();
            app.add_plugins(RegionMapsPresentationPlugin)
                .init_resource::<SceneState>()
                .insert_resource(page(RegionMap::Campaign.page()));
            let mut data = campaign_data();
            if let Some(zone) = data.zones[1].as_mut() {
                zone.battle = battle;
            }
            app.world_mut()
                .resource_mut::<SceneState>()
                .snapshot
                .campaign = Some(data);
            install_map_image(&mut app, RegionMap::Campaign);
            install_markers(&mut app, RegionMap::Campaign, campaign_markers());
            app.update();
            app.world_mut()
                .query_filtered::<&UiTransform, With<BattleMark>>()
                .iter(app.world())
                .map(|turn| turn.rotation.as_degrees())
                .collect::<Vec<_>>()
        };
        assert_eq!(marks(false).len(), 0);
        let [turn] = marks(true)[..] else {
            panic!("one sword over the area in battle");
        };
        // 225 degrees clockwise from point up, which `Rot2` reads back as -135.
        assert!((turn + 135.0).abs() < 1e-3, "{turn}");
    }

    #[test]
    fn the_help_line_follows_the_besieged_answer() {
        let mut snapshot = SceneSnapshot::default();
        assert_eq!(RegionMap::Besieged.help(&snapshot), AWAITING_HELP);
        snapshot.conquest_world = Some(besieged_world(None));
        assert_eq!(RegionMap::Besieged.help(&snapshot), CALCULATING_HELP);
        snapshot.conquest_world = Some(besieged_world(Some(BesiegedInfo::default())));
        assert_eq!(RegionMap::Besieged.help(&snapshot), "");
        assert_eq!(RegionMap::Colonization.help(&snapshot), "");
        assert_eq!(RegionMap::Campaign.help(&snapshot), AWAITING_HELP);
    }

    #[test]
    fn installed_help_lines_match_when_available() {
        let Some(root) = super::super::conquest_map::install_with_localities() else {
            return;
        };
        let messages = ffxi_dat::MenuTextTable::open_from_root(&root, 55648);
        assert_eq!(messages.get(5), Some(CALCULATING_HELP));
        assert_eq!(messages.get(6), Some(AWAITING_HELP));
    }

    #[test]
    fn the_top_panel_stands_opposite_the_cursor_half() {
        const ASPECT: f32 = 16.0 / 9.0;
        let middle = ASPECT * 0.5;
        assert_eq!(panel_region(middle - 0.01, ASPECT), HudRegion::RightMenus);
        assert_eq!(panel_region(middle, ASPECT), HudRegion::LeftStack);
        assert_eq!(panel_region(middle + 0.01, ASPECT), HudRegion::LeftStack);
    }

    /// The region of the context panel, which is the surface drawn over the map.
    fn panel_places(app: &mut App) -> Vec<HudRegion> {
        app.world_mut()
            .query_filtered::<&HudPlace, With<GlobalZIndex>>()
            .iter(app.world())
            .map(|place| place.region)
            .filter(|region| *region != HudRegion::RightColumn)
            .collect()
    }

    #[test]
    fn the_top_panel_follows_the_cursor_across_the_window() {
        for map in [RegionMap::Besieged, RegionMap::Colonization] {
            let mut app = App::new();
            app.add_plugins(RegionMapsPresentationPlugin)
                .init_resource::<SceneState>()
                .insert_resource(page(map.page()));
            app.world_mut()
                .resource_mut::<SceneState>()
                .snapshot
                .colonization = Some(ColonizationInfo::default());
            install_markers(&mut app, map, colonization_markers());
            app.update();
            // Without a zone the cursor opens left of the middle.
            assert_eq!(panel_places(&mut app), [HudRegion::RightMenus], "{map:?}");
            for (x, region) in [(1.0, HudRegion::LeftStack), (0.0, HudRegion::RightMenus)] {
                let mut view = app.world_mut().resource_mut::<RegionView>();
                let (_, map_view) = view.0.as_mut().expect("an open page");
                map_view.origin.x = x - map_view.cursor.position.x * MAP_SIDE;
                app.update();
                assert_eq!(panel_places(&mut app), [region], "{map:?}");
            }
        }
    }

    #[test]
    fn a_request_empties_the_campaign_view_until_a_table_completes() {
        let mut app = App::new();
        app.add_plugins(RegionMapsPresentationPlugin)
            .init_resource::<SceneState>();
        let campaign = |refresh| CampaignInfluence {
            refresh,
            ..Default::default()
        };
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .campaign = Some(campaign(3));
        let shown = |app: &App| {
            let scene = app.world().resource::<SceneState>();
            app.world()
                .resource::<CampaignView>()
                .data(&scene.snapshot)
                .map(|data| data.refresh)
        };
        app.update();
        assert_eq!(shown(&app), Some(3));

        app.world_mut().write_message(RegionInfoRequested);
        app.update();
        assert_eq!(shown(&app), None);

        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .campaign = Some(campaign(4));
        app.update();
        assert_eq!(shown(&app), Some(4));
    }

    #[test]
    fn a_composition_without_input_mode_draws_nothing() {
        let mut app = App::new();
        app.add_plugins(RegionMapsPresentationPlugin);
        app.update();
        assert_eq!(surfaces(&mut app), 0);
        assert!(app
            .world()
            .contains_resource::<RegionMapsPresentationReady>());
    }

    #[test]
    fn installed_region_maps_are_decodable_when_available() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let root = Arc::new(root);
        let mut images = Assets::<Image>::default();
        let mut content = RegionMapContent::default();
        for map in RegionMap::ALL {
            let handle = content
                .image(map, Some(&root), &mut images)
                .unwrap_or_else(|| panic!("installed {} map texture", map.title()));
            assert_eq!(content.image(map, Some(&root), &mut images), Some(handle));
        }
        assert!(content
            .image(RegionMap::Besieged, None, &mut images)
            .is_none());
        assert!(content.images.is_empty());
    }
}

#[cfg(test)]
mod layout_tests {
    use super::*;
    use crate::hud::row_budget_probe::{app, assert_fixed, cases};
    use kuluu_snapshot::BesiegedStronghold;

    /// The panel of each kind with full values, on the side of the left stack.
    fn spawn_kind(mut commands: Commands, kind: Res<Kind>) {
        let key = SurfaceKey {
            map: RegionMap::Besieged,
            image: None,
            selected: None,
            panel: HudRegion::LeftStack,
            besieged: None,
            unavailable: false,
            colonization: None,
            campaign: None,
        };
        let force = BesiegedStronghold {
            overview_level: 99,
            overview_orders: 2,
            orders: 2,
            forces: 250,
            level: 99,
            counts: [250, 250],
        };
        let data = BesiegedInfo {
            al_zahbi_orders: 1,
            strongholds: [force; 3],
            ..Default::default()
        };
        let markers = RegionMarkerSet::default();
        match kind.0 {
            TopPanel::Overview => spawn_panel(&mut commands, &key, |panel| {
                overview_rows(panel, Some(data));
            }),
            TopPanel::Stronghold(index) => spawn_panel(&mut commands, &key, |panel| {
                stronghold_rows(panel, index, Some(data), &markers);
            }),
            TopPanel::CoalitionRank => spawn_panel(&mut commands, &key, |panel| {
                rank_rows(
                    panel,
                    ColonizationInfo {
                        coalition_ranks: [99; 6],
                        ..Default::default()
                    },
                );
            }),
            TopPanel::CampaignArea(_) => spawn_panel(&mut commands, &key, |panel| {
                campaign_area_rows(
                    panel,
                    CampaignZone {
                        owner: 1,
                        fortifications: 999,
                        fortifications_max: 999,
                        resources: 999,
                        resources_max: 999,
                        influence: [250; 4],
                        ..Default::default()
                    },
                );
            }),
            TopPanel::Nation(index) => spawn_panel(&mut commands, &key, |panel| {
                nation_rows(panel, index, CampaignNation::default());
            }),
            TopPanel::ColonizationArea(_) | TopPanel::ControlledAreas => {
                unreachable!("shorter than the coalition ranks")
            }
        }
    }

    #[derive(Resource)]
    struct Kind(TopPanel);

    #[test]
    fn the_window_is_clear_of_the_log_or_may_cover_it() {
        for (window, scale) in cases() {
            for kind in [
                TopPanel::Overview,
                TopPanel::Stronghold(0),
                TopPanel::CoalitionRank,
                TopPanel::CampaignArea(0),
                TopPanel::Nation(0),
            ] {
                let mut laid = app(window, scale);
                laid.insert_resource(Kind(kind))
                    .add_systems(Startup, spawn_kind);
                let case = format!("{window} x{scale} {kind:?}");
                assert_fixed::<Surface>(&mut laid, window, scale, Some(2.0), &case);
            }
        }
    }
}
