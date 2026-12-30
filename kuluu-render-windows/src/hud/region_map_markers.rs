//! The markers of the Besieged, Campaign and Colonization maps: which ones
//! show, where the map opens and how each is drawn.
//!
//! Positions, label sides, kinds and names all come from the install
//! (`ffxi_dat::region_markers`). The emblems are Kuluu's own.

use std::sync::Arc;

use bevy::prelude::*;
use ffxi_dat::conquest_regions::LabelSide;
use ffxi_dat::region_markers::{
    read_region_markers, RegionMarker, RegionMarkerKind, RegionMarkerMap,
};
use ffxi_dat::DatRoot;
use kuluu_snapshot::{CampaignInfluence, ConquestControl};

use super::conquest_cursor::{ConquestCursor, MapView};
use super::conquest_map::ConquestMapLocations;
use super::conquest_presenter::{anchor, side_box, side_margin, spawn_marker, Crest, MarkerStyle};
use super::region_maps::RegionMap;
use super::style::{self, Length};

const REGION_NAME_FILE: u32 = 55654;
const ZONE_NAME_FILE: u32 = 55661;

const EMBLEM: Length = Length::points(22.0);
const ORB: Length = Length::points(12.0);
/// A Campaign area whose owner has not been received: the reference's "?"
/// disc is about 15 of 720 high.
const UNKNOWN_AREA: Length = Length::points(15.0);
/// The heroism gauge under the selected Campaign area; it is full at 100.
const HEROISM_WIDTH: Length = Length::points(22.0);
const HEROISM_HEIGHT: Length = Length::points(3.0);

/// The heroism gauge of the Campaign area under the cursor.
#[derive(Component)]
pub(super) struct HeroismGauge;

/// The parts of the sword over a Campaign area in battle, Kuluu-owned shapes drawn by
/// [`spawn_battle_mark`].
const SWORD_GUARD_WIDTH: Length = Length::points(10.0);
const SWORD_GUARD_HEIGHT: Length = Length::points(3.0);
const SWORD_BLADE_WIDTH: Length = Length::points(4.0);
const SWORD_BLADE_LENGTH: Length = Length::points(14.0);
const SWORD_GRIP_WIDTH: Length = Length::points(3.0);
const SWORD_GRIP_LENGTH: Length = Length::points(5.0);
/// Clockwise from point up, so the point is down and left and the hilt up and right.
const SWORD_TURN_DEGREES: f32 = 225.0;

/// The mark of a Campaign area in battle.
#[derive(Component)]
pub(super) struct BattleMark;

/// The sprites of the Campaign map's four seats.
const SPRITE_SAN_DORIA: u16 = 4;
const SPRITE_BASTOK: u16 = 5;
const SPRITE_WINDURST: u16 = 6;
/// The sprite of the Besieged map's Empire of Aht Urhgan seat.
const SPRITE_AHT_URHGAN: u16 = 18;
/// The sprite of the Colonization map's city.
const SPRITE_ADOULIN: u16 = 21;

impl RegionMap {
    const fn marker_map(self) -> RegionMarkerMap {
        match self {
            Self::Besieged => RegionMarkerMap::Besieged,
            Self::Campaign => RegionMarkerMap::Campaign,
            Self::Colonization => RegionMarkerMap::Colonization,
        }
    }

    /// The marker the page opens on when the current zone has none. The
    /// reference opened Campaign on Jeuno and Colonization on its city, and
    /// Besieged with the Empire and West Aht Urhgan in view.
    const fn home_marker(self) -> usize {
        match self {
            Self::Campaign => 3,
            Self::Besieged | Self::Colonization => 0,
        }
    }
}

/// One map's markers with their installed names.
#[derive(Debug, Clone, Default)]
pub struct RegionMarkerSet {
    markers: Vec<(RegionMarker, String)>,
    points: ConquestMapLocations,
}

impl RegionMarkerSet {
    pub fn load(root: &Arc<DatRoot>, map: RegionMap) -> Option<Self> {
        let markers = read_region_markers(root.root(), map.marker_map())?;
        let regions = ffxi_dat::MenuTextTable::open_from_root(root, REGION_NAME_FILE);
        let zones = ffxi_dat::MenuTextTable::open_from_root(root, ZONE_NAME_FILE);
        Some(Self::new(
            markers
                .into_iter()
                .map(|marker| {
                    let table = if marker.zone_name { &zones } else { &regions };
                    let name = table.get(marker.text_id).unwrap_or_default().trim();
                    (marker, name.to_owned())
                })
                .collect(),
        ))
    }

    pub(super) fn new(markers: Vec<(RegionMarker, String)>) -> Self {
        // An entry the reference never draws must not take the cursor.
        let points = ConquestMapLocations::of_points(markers.iter().map(|(marker, _)| {
            if marker.used {
                Vec2::new(marker.map_x, marker.map_y)
            } else {
                Vec2::splat(-1.0)
            }
        }));
        Self { markers, points }
    }

    pub fn points(&self) -> &ConquestMapLocations {
        &self.points
    }

    #[cfg(test)]
    fn name(&self, index: usize) -> Option<&str> {
        self.markers.get(index).map(|(_, name)| name.as_str())
    }

    pub fn marker(&self, index: usize) -> Option<&RegionMarker> {
        self.markers.get(index).map(|(marker, _)| marker)
    }

    /// The installed name of `zone`'s marker.
    pub fn zone_name(&self, zone: u16) -> Option<&str> {
        self.markers
            .iter()
            .find(|(marker, _)| marker.used && marker.zone == Some(zone))
            .map(|(_, name)| name.as_str())
    }

    /// Opens on the marker of `zone`, or on the map's home marker.
    pub fn open(&self, map: RegionMap, zone: Option<u16>, aspect: f32) -> MapView {
        let current = zone.and_then(|zone| {
            self.markers
                .iter()
                .position(|(marker, _)| marker.used && marker.zone == Some(zone))
        });
        let position = self
            .markers
            .get(current.unwrap_or(map.home_marker()))
            .map_or(Vec2::splat(0.5), |(marker, _)| {
                Vec2::new(marker.map_x, marker.map_y)
            });
        MapView::on(ConquestCursor::at(&self.points, position), aspect)
    }

    /// The marker under the cursor.
    pub fn selected(view: &MapView) -> Option<usize> {
        use ffxi_dat::conquest_regions::ConquestMarker;
        match view.cursor.candidates.first()? {
            ConquestMarker::Region(index) => Some(*index),
            ConquestMarker::City(_) => None,
        }
    }

    /// Draws the markers that show with `selected` under the cursor. A zone
    /// of the Besieged and Colonization maps shows only while its region or
    /// one of that region's zones is selected. A Campaign area always shows,
    /// names itself only under the cursor, and takes its owner's colour once
    /// `campaign` data names it. With `unavailable` Besieged data, a region
    /// takes the unknown marker.
    pub fn spawn(
        &self,
        parent: &mut ChildSpawnerCommands,
        map: RegionMap,
        selected: Option<usize>,
        candescence: Option<u8>,
        unavailable: bool,
        campaign: Option<&CampaignInfluence>,
    ) {
        let region = selected
            .and_then(|index| self.markers.get(index))
            .map(|(marker, _)| marker.region);
        for (index, (marker, name)) in self.markers.iter().enumerate() {
            if !marker.used {
                continue;
            }
            let campaign_area = map == RegionMap::Campaign && marker.kind == RegionMarkerKind::Zone;
            if marker.kind == RegionMarkerKind::Zone
                && !campaign_area
                && region != Some(marker.region)
            {
                continue;
            }
            let label = if campaign_area && selected != Some(index) {
                ""
            } else {
                name.as_str()
            };
            let holds_candescence = candescence.is_some_and(|at| usize::from(at) == index);
            let data = campaign.filter(|_| campaign_area);
            let area = data.and_then(|data| *data.zones.get(usize::from(marker.area))?);
            let position = Vec2::new(marker.map_x, marker.map_y);
            spawn_marker(
                parent,
                position,
                label,
                marker.label_side,
                data.map_or_else(
                    || marker_style(marker, campaign_area, holds_candescence, unavailable),
                    |data| campaign_area_style(data, marker.area),
                ),
            );
            if area.is_some_and(|area| area.battle) {
                spawn_battle_mark(parent, position);
            }
            if let Some(area) = area.filter(|_| selected == Some(index)) {
                spawn_heroism(parent, position, area.heroism);
            }
        }
    }
}

/// A Campaign area's marker once a table arrived. An area no part has named draws grey, as an
/// unowned one does (docs/w653-observations-implement-084c-w653-20261226.json).
fn campaign_area_style(data: &CampaignInfluence, area: u8) -> MarkerStyle {
    let zone = data.zones.get(usize::from(area)).copied().flatten();
    owned_area_style(zone.map_or(0, |zone| zone.owner))
}

/// An area's marker in its owner's colour. Owner codes 1 to 4 are San d'Oria,
/// Bastok, Windurst and the beastmen; the reference showed red, blue, yellow,
/// purple and grey markers, and which code takes which is not observed.
fn owned_area_style(owner: u8) -> MarkerStyle {
    let color = match owner {
        1 => style::theme::DANGER,
        2 => style::theme::DANGER.rotate_hue(225.0),
        3 => style::theme::WARN,
        4 => style::theme::DANGER.rotate_hue(280.0),
        _ => style::theme::MUTED,
    };
    MarkerStyle {
        size: ORB,
        round: true,
        color,
        label: style::theme::TEXT,
        crest: None,
    }
}

/// A sword across the area's marker, its point down and left, for the battle bit of s2c 0x071
/// mode 2 (docs/campaign-research-20261202.md).
fn spawn_battle_mark(map: &mut ChildSpawnerCommands, position: Vec2) {
    let part = |width: Length, height: Val, color: Color| {
        (
            Node {
                width: width.val(),
                height,
                flex_shrink: 0.0,
                border: UiRect::all(Length::points(0.5).val()),
                ..default()
            },
            BackgroundColor(color),
            BorderColor::all(Color::BLACK.with_alpha(0.8)),
        )
    };
    map.spawn(anchor(position)).with_children(|point| {
        point
            .spawn((
                BattleMark,
                Node {
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    flex_shrink: 0.0,
                    ..default()
                },
                UiTransform::from_rotation(Rot2::degrees(SWORD_TURN_DEGREES)),
            ))
            .with_children(|sword| {
                sword.spawn(part(
                    SWORD_BLADE_WIDTH,
                    SWORD_BLADE_LENGTH.val(),
                    style::theme::TEXT,
                ));
                sword.spawn(part(
                    SWORD_GUARD_WIDTH,
                    SWORD_GUARD_HEIGHT.val(),
                    style::theme::COIN_EDGE,
                ));
                sword.spawn(part(
                    SWORD_GRIP_WIDTH,
                    SWORD_GRIP_LENGTH.val(),
                    style::theme::COIN_FACE,
                ));
            });
    });
}

fn spawn_heroism(map: &mut ChildSpawnerCommands, position: Vec2, heroism: u8) {
    let share = (f32::from(heroism) / 100.0).min(1.0);
    map.spawn(anchor(position)).with_children(|point| {
        point
            .spawn(side_box(LabelSide::Below))
            .with_children(|below| {
                below
                    .spawn((
                        HeroismGauge,
                        Node {
                            width: HEROISM_WIDTH.val(),
                            height: HEROISM_HEIGHT.val(),
                            flex_shrink: 0.0,
                            margin: side_margin(LabelSide::Below),
                            ..default()
                        },
                        BackgroundColor(Color::BLACK.with_alpha(0.6)),
                    ))
                    .with_child((
                        Node {
                            width: Val::Percent(share * 100.0),
                            height: Val::Percent(100.0),
                            ..default()
                        },
                        BackgroundColor(style::theme::GOOD),
                    ));
            });
    });
}

fn marker_style(
    marker: &RegionMarker,
    campaign_area: bool,
    candescence: bool,
    unavailable: bool,
) -> MarkerStyle {
    let orb = |crest| MarkerStyle {
        size: ORB,
        round: true,
        color: style::theme::MUTED,
        label: style::theme::TEXT,
        crest,
    };
    let emblem = |crest, label| MarkerStyle {
        size: EMBLEM,
        round: false,
        color: style::theme::TEXT,
        label,
        crest: Some(crest),
    };
    match marker.kind {
        RegionMarkerKind::Seat => {
            let crest = match marker.sprite {
                SPRITE_SAN_DORIA => Crest::Nation(ConquestControl::SanDOria),
                SPRITE_BASTOK => Crest::Nation(ConquestControl::Bastok),
                SPRITE_WINDURST => Crest::Nation(ConquestControl::Windurst),
                SPRITE_AHT_URHGAN => Crest::AhtUrhgan,
                SPRITE_ADOULIN => Crest::Adoulin,
                _ => Crest::Jeuno,
            };
            emblem(crest, style::theme::CITY_LABEL)
        }
        RegionMarkerKind::Stronghold => emblem(
            Crest::Nation(ConquestControl::Beastmen),
            style::theme::STRONGHOLD_LABEL,
        ),
        RegionMarkerKind::Front => MarkerStyle {
            size: Length::points(0.0),
            round: false,
            color: Color::NONE,
            label: style::theme::FRONT_LABEL,
            crest: Some(Crest::Blank),
        },
        _ if candescence => emblem(Crest::Candescence, style::theme::TEXT),
        _ if campaign_area => MarkerStyle {
            size: UNKNOWN_AREA,
            ..orb(Some(Crest::Unknown))
        },
        RegionMarkerKind::Territory if unavailable => orb(Some(Crest::Unavailable)),
        RegionMarkerKind::Territory | RegionMarkerKind::Zone => orb(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ASPECT: f32 = 16.0 / 9.0;

    fn set() -> RegionMarkerSet {
        let marker = |region, zone, x: f32, kind| {
            (
                RegionMarker {
                    region,
                    zone,
                    text_id: 0,
                    zone_name: false,
                    map_x: x,
                    map_y: x,
                    label_side: LabelSide::Above,
                    kind,
                    sprite: 0,
                    area: 0,
                    used: true,
                },
                format!("at {x}"),
            )
        };
        RegionMarkerSet::new(vec![
            marker(1, None, 0.1, RegionMarkerKind::Seat),
            marker(2, None, 0.3, RegionMarkerKind::Territory),
            marker(2, Some(48), 0.5, RegionMarkerKind::Zone),
        ])
    }

    #[test]
    fn unavailable_data_marks_each_region_unknown() {
        let set = set();
        let (seat, region) = (&set.markers[0].0, &set.markers[1].0);
        assert_eq!(
            marker_style(region, false, false, true).crest,
            Some(Crest::Unavailable)
        );
        assert_eq!(marker_style(region, false, false, false).crest, None);
        assert_eq!(
            marker_style(seat, false, false, true).crest,
            marker_style(seat, false, false, false).crest
        );
    }

    #[test]
    fn a_campaign_area_with_no_table_is_a_larger_unknown_disc() {
        let set = set();
        let area = &set.markers[2].0;
        let style = marker_style(area, true, false, false);
        assert_eq!(style.crest, Some(Crest::Unknown));
        assert_eq!(style.size, UNKNOWN_AREA);
        assert!(style.round);
    }

    #[test]
    fn the_adoulin_city_seat_takes_its_own_emblem() {
        let set = set();
        let mut seat = set.markers[0].0;
        let crest = |marker: &RegionMarker| marker_style(marker, false, false, false).crest;
        assert_eq!(crest(&seat), Some(Crest::Jeuno));
        seat.sprite = SPRITE_ADOULIN;
        assert_eq!(crest(&seat), Some(Crest::Adoulin));
    }

    #[test]
    fn the_aht_urhgan_seat_takes_its_own_emblem() {
        let set = set();
        let mut seat = set.markers[0].0;
        seat.sprite = SPRITE_AHT_URHGAN;
        let style = marker_style(&seat, false, false, false);
        assert_eq!(style.crest, Some(Crest::AhtUrhgan));
    }

    #[test]
    fn each_campaign_owner_has_its_own_area_colour() {
        let colors: Vec<Color> = (0..=4).map(|owner| owned_area_style(owner).color).collect();
        for (index, color) in colors.iter().enumerate() {
            assert!(
                !colors[..index].contains(color),
                "owner {index}: {colors:?}"
            );
            assert_eq!(owned_area_style(index as u8).crest, None);
        }
    }

    #[test]
    fn an_area_no_part_named_draws_as_an_unowned_one() {
        let mut data = CampaignInfluence::default();
        data.zones[0] = Some(kuluu_snapshot::CampaignZone {
            owner: 1,
            ..Default::default()
        });
        assert_eq!(
            campaign_area_style(&data, 0).color,
            owned_area_style(1).color
        );
        let unnamed = campaign_area_style(&data, 13);
        assert_eq!(unnamed.color, owned_area_style(0).color);
        assert_eq!(unnamed.crest, None);
    }

    #[test]
    fn the_map_opens_on_the_current_zone_or_the_home_marker() {
        let set = set();
        let view = set.open(RegionMap::Besieged, Some(48), ASPECT);
        assert_eq!(RegionMarkerSet::selected(&view), Some(2));
        let view = set.open(RegionMap::Besieged, Some(100), ASPECT);
        assert_eq!(view.cursor.position, Vec2::splat(0.1));
        assert_eq!(RegionMarkerSet::selected(&view), Some(0));
    }

    #[test]
    fn installed_maps_name_their_markers_when_available() {
        let Some(root) = super::super::conquest_map::install_with_localities() else {
            return;
        };
        let root = Arc::new(root);
        let load = |map| RegionMarkerSet::load(&root, map).expect("installed markers");
        let besieged = load(RegionMap::Besieged);
        assert_eq!(besieged.name(0), Some("Empire of Aht Urhgan"));
        assert_eq!(
            besieged.marker(0).map(|marker| marker.sprite),
            Some(SPRITE_AHT_URHGAN)
        );
        assert_eq!(besieged.name(6), Some("Al Zahbi"));
        let campaign = load(RegionMap::Campaign);
        assert_eq!(campaign.name(3), Some("Jeuno"));
        assert_eq!(campaign.name(9), Some("The Norvallen Front"));
        let colonization = load(RegionMap::Colonization);
        assert_eq!(colonization.name(0), Some("The Sacred City of Adoulin"));
        assert_eq!(
            colonization.marker(0).map(|marker| marker.sprite),
            Some(SPRITE_ADOULIN)
        );
        assert_eq!(colonization.name(1), Some("Yahse Hunting Grounds"));
        assert_eq!(colonization.name(8), Some("Ra'Kaznar"));
        assert_eq!(colonization.name(9), Some("Western Adoulin"));
    }
}
