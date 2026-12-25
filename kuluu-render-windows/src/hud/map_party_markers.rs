//! Party and alliance members on the Full Map.
//!
//! The reference draws no member marker when the Map opens. Entering the
//! Markers list names the members and draws a square for each, blue for the
//! player's own party and teal for the other alliance parties. Positions and
//! membership hold from the open until the Map closes
//! (docs/alliance-paired-observations-survey-5ef9-w58-20261203.json,
//! docs/alliance-paired-observations-survey-5ef9-w65-20261204.json,
//! docs/alliance-map-party-icon-trial-20261203.json). The Compass keeps live
//! positions and is not touched here.

use bevy::prelude::*;
use kuluu_snapshot::PartyMember;

use kuluu_render_core::components::{InGameEntity, IsSelf, WorldEntity};
use kuluu_render_core::map_state::{
    MemberFloorMapNumbers, SelfFloorMapNumber, SelfFloorMapNumberSet,
};
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_ui::input_mode::InputMode;

use crate::hud::map_screen::{
    map_open, party_list_name, MapScreenOverlayLayer, MapScreenState, MapSubMode, MapView,
    MARKER_PAGES, MARKER_SLOT_ROWS,
};
use crate::hud::style::pt;

const PIN_SIZE: f32 = 9.0;
const PIN_EDGE: f32 = 1.5;
const OWN_PARTY_COLOR: Color = Color::srgb_u8(48, 52, 190);
const ALLIED_COLOR: Color = Color::srgb_u8(0, 138, 128);
const PIN_EDGE_COLOR: Color = Color::srgb_u8(200, 210, 230);

/// One member as the Map held it when it opened.
#[derive(Debug, Clone, PartialEq)]
pub struct PartyPin {
    pub id: u32,
    pub name: String,
    /// Bevy world position.
    pub position: Vec3,
    pub allied: bool,
}

impl PartyPin {
    pub fn color(&self) -> Color {
        if self.allied {
            ALLIED_COLOR
        } else {
            OWN_PARTY_COLOR
        }
    }
}

#[derive(Resource, Debug, Default)]
pub struct MapPartySnapshot {
    pub pins: Vec<PartyPin>,
}

impl MapScreenState {
    pub fn party_pages(&self) -> usize {
        self.party_rows.div_ceil(MARKER_SLOT_ROWS)
    }

    /// One left or right step through the Markers list pages: the party pages
    /// first, then the personal marker pages.
    pub fn turn_marker_page(&mut self, dir: i32) {
        let party = self.party_pages();
        let pages = party + MARKER_PAGES;
        let at = self
            .party_page
            .unwrap_or(party + self.marker_page % MARKER_PAGES);
        let next = (at as i32 + dir).rem_euclid(pages as i32) as usize;
        self.party_page = (next < party).then_some(next);
        if next >= party {
            self.marker_page = next - party;
        }
    }
}

pub struct MapPartyMarkerPlugin;

impl Plugin for MapPartyMarkerPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MapPartySnapshot>().add_systems(
            Update,
            (snapshot_map_party, draw_map_party_pins)
                .chain()
                .after(crate::hud::map_screen::reset_map_screen_on_open)
                .after(SelfFloorMapNumberSet),
        );
    }
}

/// The members to hold: those in the player's zone with a loaded actor on the
/// player's map, the player's own party first. The reference also skips a member
/// without an actor on a server that answers no position request, and one who
/// stands on another map of the zone
/// (docs/full-map-party-cases-paired-observations-implement-b978-w40-20261222.json).
pub fn party_pins(
    party: &[PartyMember],
    self_id: Option<u32>,
    zone: u16,
    on_players_map: impl Fn(u32) -> bool,
    position_of: impl Fn(u32) -> Option<Vec3>,
) -> Vec<PartyPin> {
    let own_party = party
        .iter()
        .find(|m| Some(m.id) == self_id)
        .map_or(0, |m| m.party_no);
    let mut pins: Vec<PartyPin> = party
        .iter()
        // The server sends zone 0 for a member in the player's own zone.
        .filter(|m| m.id != 0 && Some(m.id) != self_id && (m.zone_no == 0 || m.zone_no == zone))
        .filter(|m| on_players_map(m.id))
        .filter_map(|m| {
            Some(PartyPin {
                id: m.id,
                name: m.name.clone().unwrap_or_default(),
                position: position_of(m.id)?,
                allied: m.party_no != own_party,
            })
        })
        .collect();
    pins.sort_by_key(|pin| pin.allied);
    pins
}

/// A row of a party page of the Markers list. An empty row has no icon.
pub struct PartyRow {
    pub name: String,
    pub icon: Option<Color>,
    pub is_cursor: bool,
}

pub fn party_page_rows(pins: &[PartyPin], state: &MapScreenState) -> Vec<PartyRow> {
    let first = state.party_page.unwrap_or(0) * MARKER_SLOT_ROWS;
    (0..MARKER_SLOT_ROWS)
        .map(|i| {
            let pin = pins.get(first + i);
            PartyRow {
                name: pin.map(|p| party_list_name(&p.name)).unwrap_or_default(),
                icon: pin.map(PartyPin::color),
                is_cursor: i == state.cursor,
            }
        })
        .collect()
}

fn snapshot_map_party(
    mode: Res<InputMode>,
    scene: Res<SceneState>,
    actors: Query<(&Transform, &WorldEntity), Without<IsSelf>>,
    self_floor: Option<Res<SelfFloorMapNumber>>,
    member_floors: Option<Res<MemberFloorMapNumbers>>,
    mut snapshot: ResMut<MapPartySnapshot>,
    mut state: ResMut<MapScreenState>,
    mut was_open: Local<bool>,
) {
    let open = map_open(&mode);
    if open && !*was_open {
        let snap = &scene.snapshot;
        let own_map = self_floor.map(|floor| floor.0);
        snapshot.pins = party_pins(
            &snap.party,
            snap.self_char_id,
            snap.zone_id.unwrap_or(0),
            |id| {
                let member_map = member_floors.as_ref().and_then(|f| f.0.get(&id).copied());
                member_map.is_none() || own_map.is_none() || member_map == own_map
            },
            |id| {
                actors
                    .iter()
                    .find(|(_, we)| we.id == id)
                    .map(|(t, _)| t.translation)
            },
        );
        state.party_rows = snapshot.pins.len();
        state.party_page = None;
    } else if !open && *was_open {
        snapshot.pins.clear();
        state.party_rows = 0;
        state.party_page = None;
    }
    *was_open = open;
}

#[derive(Component)]
struct MapPartyPin(usize);

fn draw_map_party_pins(
    mode: Res<InputMode>,
    state: Res<MapScreenState>,
    scene: Res<SceneState>,
    view: Res<MapView>,
    snapshot: Res<MapPartySnapshot>,
    layer: Query<Entity, With<MapScreenOverlayLayer>>,
    mut drawn: Query<(Entity, &MapPartyPin, &mut Node)>,
    mut commands: Commands,
) {
    let live_zone = scene.snapshot.zone_id.unwrap_or(0);
    let shown = map_open(&mode)
        && state.mode == MapSubMode::Markers
        && state.viewed_override(live_zone).is_none();
    let aabb = view.visible_aabb.filter(|_| shown);
    let at = |index: usize| {
        let pin = snapshot.pins.get(index)?;
        aabb?.world_to_uv_or_offscreen(pin.position)
    };
    let mut present = vec![false; snapshot.pins.len()];
    for (entity, pin, mut node) in &mut drawn {
        match at(pin.0) {
            Some(uv) => {
                present[pin.0] = true;
                let (left, top) = (Val::Percent(uv.x * 100.0), Val::Percent(uv.y * 100.0));
                if node.left != left || node.top != top {
                    node.left = left;
                    node.top = top;
                }
            }
            None => commands.entity(entity).despawn(),
        }
    }
    let Ok(layer) = layer.single() else {
        return;
    };
    for (index, pin) in snapshot.pins.iter().enumerate() {
        let Some(uv) = at(index).filter(|_| !present[index]) else {
            continue;
        };
        commands.spawn((
            InGameEntity,
            MapPartyPin(index),
            Node {
                position_type: PositionType::Absolute,
                left: Val::Percent(uv.x * 100.0),
                top: Val::Percent(uv.y * 100.0),
                width: pt(PIN_SIZE),
                height: pt(PIN_SIZE),
                margin: UiRect {
                    left: pt(-PIN_SIZE * 0.5),
                    top: pt(-PIN_SIZE * 0.5),
                    ..default()
                },
                border: UiRect::all(pt(PIN_EDGE)),
                ..default()
            },
            BackgroundColor(pin.color()),
            BorderColor::all(PIN_EDGE_COLOR),
            ChildOf(layer),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn member(id: u32, party_no: u8, zone_no: u16) -> PartyMember {
        PartyMember {
            id,
            name: Some(format!("m{id}")),
            party_no,
            zone_no,
            act_index: 0,
            hp: 0,
            mp: 0,
            tp: 0,
            hp_pct: 100,
            mp_pct: 100,
            main_job: 0,
            main_job_lv: 0,
            sub_job: 0,
            sub_job_lv: 0,
            is_party_leader: false,
            is_alliance_leader: false,
            is_level_sync: false,
            in_mog_house: false,
        }
    }

    #[test]
    fn pins_split_own_party_from_allies_and_skip_self_zone_and_unloaded() {
        let party = [
            member(1, 1, 234),
            member(3, 2, 234),
            member(2, 1, 234),
            member(4, 1, 235),
            member(5, 1, 234),
            member(6, 2, 0),
        ];
        let placed = |id| (id != 5).then_some(Vec3::ZERO);
        let pins = party_pins(&party, Some(1), 234, |_| true, placed);
        assert_eq!(
            pins.iter().map(|p| (p.id, p.allied)).collect::<Vec<_>>(),
            [(2, false), (3, true), (6, true)]
        );
        assert_ne!(pins[0].color(), pins[1].color());

        let pins = party_pins(&party, Some(1), 234, |id| id != 2, placed);
        assert_eq!(
            pins.iter().map(|p| p.id).collect::<Vec<_>>(),
            [3, 6],
            "a member on another map of the zone is not listed"
        );
    }

    #[test]
    fn party_pages_come_before_the_marker_pages() {
        let mut state = MapScreenState {
            party_rows: 11,
            party_page: Some(0),
            ..Default::default()
        };
        let mut seen = Vec::new();
        for _ in 0..4 {
            state.turn_marker_page(1);
            seen.push((state.party_page, state.marker_page));
        }
        assert_eq!(seen, [(Some(1), 0), (None, 0), (None, 1), (Some(0), 1)]);
    }
}
