//! Party and alliance members on the Full Map.
//!
//! A member without a loaded actor is placed from the server's answer (s2c
//! 0x0A0) to the request that the first page turn of the Markers list sends
//! (docs/map-member-pins-cause-implement-084c-w593-20261226.json).
//!
//! The reference draws no member marker when the Map opens. A party page of
//! the Markers list names the members and a square is drawn for each, blue for
//! the player's own party and teal for the other alliance parties; the personal
//! marker pages draw none (docs/alliance-map-marker-research-20261202.md, C7).
//! Positions and membership hold from the open until the Map closes
//! (docs/alliance-paired-observations-survey-5ef9-w58-20261203.json,
//! docs/alliance-paired-observations-survey-5ef9-w65-20261204.json,
//! docs/alliance-map-party-icon-trial-20261203.json). The Compass keeps live
//! positions and is not touched here.

use bevy::prelude::*;
use kuluu_snapshot::{PartyMember, ViewerEvent};

use kuluu_render_core::components::{InGameEntity, IsSelf, WorldEntity};
use kuluu_render_core::map_state::{
    MemberFloorMapNumbers, SelfFloorMapNumber, SelfFloorMapNumberSet, ServerMemberPositions,
};
use kuluu_render_core::snapshot::{EventLog, SceneState};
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
        app.init_resource::<MapPartySnapshot>()
            .init_resource::<ServerMemberPositions>()
            .add_systems(
                Update,
                (snapshot_map_party, add_server_pins, draw_map_party_pins)
                    .chain()
                    .after(crate::hud::map_screen::reset_map_screen_on_open)
                    .after(SelfFloorMapNumberSet),
            );
    }
}

/// The members to hold: those in the player's zone with a loaded actor on the
/// player's map, the player's own party first. A member without an actor joins
/// when the server reports its position ([`server_pins`]). The reference skips
/// one who stands on another map of the zone
/// (docs/full-map-party-cases-paired-observations-implement-b978-w40-20261222.json).
pub fn party_pins(
    party: &[PartyMember],
    self_id: Option<u32>,
    zone: u16,
    on_players_map: impl Fn(u32) -> bool,
    position_of: impl Fn(u32) -> Option<Vec3>,
) -> Vec<PartyPin> {
    let own_party = own_party_no(party, self_id);
    let mut pins: Vec<PartyPin> = party
        .iter()
        // The server sends zone 0 for a member in the player's own zone.
        .filter(|m| m.id != 0 && Some(m.id) != self_id && (m.zone_no == 0 || m.zone_no == zone))
        .filter(|m| on_players_map(m.id))
        .filter_map(|m| Some(pin(m, own_party, position_of(m.id)?)))
        .collect();
    pins.sort_by_key(|pin| pin.allied);
    pins
}

/// Adds a pin for each member that the server placed and that has none yet, so a
/// loaded member keeps one pin at its actor. Returns whether any pin was added.
pub fn server_pins(
    pins: &mut Vec<PartyPin>,
    party: &[PartyMember],
    self_id: Option<u32>,
    reported: &std::collections::HashMap<u32, Vec3>,
    on_players_map: impl Fn(u32) -> bool,
) -> bool {
    let own_party = own_party_no(party, self_id);
    let before = pins.len();
    for member in party {
        let Some(&position) = reported.get(&member.id) else {
            continue;
        };
        if Some(member.id) == self_id
            || pins.iter().any(|pin| pin.id == member.id)
            || !on_players_map(member.id)
        {
            continue;
        }
        pins.push(pin(member, own_party, position));
    }
    pins.sort_by_key(|pin| pin.allied);
    pins.len() != before
}

fn own_party_no(party: &[PartyMember], self_id: Option<u32>) -> u8 {
    party
        .iter()
        .find(|m| Some(m.id) == self_id)
        .map_or(0, |m| m.party_no)
}

fn pin(member: &PartyMember, own_party: u8, position: Vec3) -> PartyPin {
    PartyPin {
        id: member.id,
        name: member.name.clone().unwrap_or_default(),
        position,
        allied: member.party_no != own_party,
    }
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
    mut held: Local<Option<u32>>,
) {
    if !map_open(&mode) {
        if held.take().is_some() {
            snapshot.pins.clear();
            state.party_rows = 0;
            state.party_page = None;
        }
        return;
    }
    // Input can open the Map between the reset and this system. The reset then
    // runs one frame later and clears `party_rows`, so the count decides, not
    // this system's own view of the open edge.
    if state.opens != held.unwrap_or(0) {
        *held = Some(state.opens);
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
    }
}

/// Takes the s2c 0x0A0 replies that arrive while the Map is open and pins the
/// members that have no loaded actor. Older replies are ignored, and a zone
/// change drops the held ones.
fn add_server_pins(
    mode: Res<InputMode>,
    scene: Res<SceneState>,
    events: Option<Res<EventLog>>,
    self_floor: Option<Res<SelfFloorMapNumber>>,
    member_floors: Option<Res<MemberFloorMapNumbers>>,
    mut reported: ResMut<ServerMemberPositions>,
    mut snapshot: ResMut<MapPartySnapshot>,
    mut state: ResMut<MapScreenState>,
    mut open_since: Local<Option<(u64, u16)>>,
) {
    let zone = scene.snapshot.zone_id.unwrap_or(0);
    let Some(events) = events.filter(|_| map_open(&mode)) else {
        if open_since.take().is_some() {
            reported.0.clear();
        }
        return;
    };
    let (cursor, open_zone) = *open_since.get_or_insert((events.pushed_total, zone));
    if open_zone != zone {
        reported.0.clear();
        snapshot.pins.clear();
        state.party_rows = 0;
        state.party_page = None;
    }
    for (index, event) in events.recent_with_index() {
        if index < cursor {
            continue;
        }
        if let ViewerEvent::MapGroupMember {
            id,
            zone: member_zone,
            pos,
        } = event
        {
            if *member_zone == zone {
                reported
                    .0
                    .insert(*id, kuluu_render_core::coords::ffxi_to_bevy(*pos));
            }
        }
    }
    *open_since = Some((events.pushed_total, zone));
    let own_map = self_floor.map(|floor| floor.0);
    let added = server_pins(
        &mut snapshot.pins,
        &scene.snapshot.party,
        scene.snapshot.self_char_id,
        &reported.0,
        // The map number of a reported position arrives a frame after the reply.
        |id| match (member_floors.as_ref(), own_map) {
            (Some(floors), Some(own_map)) => floors.0.get(&id) == Some(&own_map),
            _ => true,
        },
    );
    if added {
        state.party_rows = snapshot.pins.len();
    }
}

/// Whether the member squares draw: only while a party page of the Markers list
/// shows, on the map of the player's own zone.
fn pins_shown(map_is_open: bool, state: &MapScreenState, live_zone: u16) -> bool {
    map_is_open
        && state.mode == MapSubMode::Markers
        && state.party_page.is_some()
        && state.viewed_override(live_zone).is_none()
}

#[derive(Component)]
struct MapPartyPin(u32);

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
    let shown = pins_shown(map_open(&mode), &state, live_zone);
    let aabb = view.visible_aabb.filter(|_| shown);
    let at = |pin: &PartyPin| aabb?.world_to_uv_or_offscreen(pin.position);
    let mut present = std::collections::HashSet::new();
    for (entity, drawn_pin, mut node) in &mut drawn {
        let held = snapshot.pins.iter().find(|pin| pin.id == drawn_pin.0);
        match held.and_then(&at) {
            Some(uv) => {
                present.insert(drawn_pin.0);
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
    for pin in &snapshot.pins {
        let Some(uv) = at(pin).filter(|_| !present.contains(&pin.id)) else {
            continue;
        };
        commands.spawn((
            InGameEntity,
            MapPartyPin(pin.id),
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
    fn a_reported_member_without_an_actor_gets_one_pin() {
        let party = [
            member(1, 1, 234),
            member(2, 1, 234),
            member(3, 2, 234),
            member(4, 1, 234),
        ];
        let loaded = |id| (id == 2).then_some(Vec3::ZERO);
        let mut pins = party_pins(&party, Some(1), 234, |_| true, loaded);
        let reported = [1, 2, 3, 4, 9]
            .map(|id| (id, Vec3::X))
            .into_iter()
            .collect();
        assert!(server_pins(&mut pins, &party, Some(1), &reported, |id| id != 4));
        assert_eq!(
            pins.iter()
                .map(|p| (p.id, p.allied, p.position))
                .collect::<Vec<_>>(),
            [(2, false, Vec3::ZERO), (3, true, Vec3::X)],
            "self, a stranger and a member on another map get no pin; a loaded member keeps one"
        );
        assert!(!server_pins(&mut pins, &party, Some(1), &reported, |id| id != 4));
    }

    #[test]
    fn member_squares_draw_only_while_a_party_page_shows() {
        let mut state = MapScreenState {
            mode: MapSubMode::Markers,
            party_rows: 1,
            party_page: Some(0),
            ..Default::default()
        };
        assert!(pins_shown(true, &state, 230));
        assert!(!pins_shown(false, &state, 230));
        for personal_page in 0..MARKER_PAGES {
            state.turn_marker_page(1);
            assert_eq!(state.marker_page, personal_page);
            assert!(!pins_shown(true, &state, 230));
        }
        state.turn_marker_page(1);
        assert!(pins_shown(true, &state, 230));
        state.mode = MapSubMode::Command;
        assert!(!pins_shown(true, &state, 230));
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
