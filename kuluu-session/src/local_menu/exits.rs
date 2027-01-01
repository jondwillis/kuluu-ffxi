//! The Mog House door: which menu it opens, and its second destination list.

use ffxi_proto::decode::ServerLoginMyroom;
use kuluu_snapshot::ChoiceColorRun;

use super::{
    district_rows, Action, Menu, MenuView, MogHouseExit, MyRoomInfo, CHANGE_FLOORS_ROW,
    DIALOG_COLOR_UNAVAILABLE, MH_DOOR_ENTITY_ID, MH_DOOR_NAME, MOG_GARDEN_ROW, WHERE_TO_PROMPT,
};

/// The errors entry of the dim Mog Garden row
/// (docs/charts/chat-client-side-lines.md#refusals-of-other-menus).
pub(super) const NOT_READY_FOR_MOG_GARDENS: usize = 190;

/// What the exit door offers, derived from session state in one place.
///
/// On the first floor the exit bit of the login packet decides it alone. The bit
/// is non-zero only after the region's exit quest
/// (vendor/server/src/map/packets/s2c/0x00a_login.cpp GetMogHouseLeavingFlag).
/// The second floor always lists the destinations
/// (docs/charts/slash-commands-mog-house-words.md, "The exit list").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MogExitOptions {
    ConfirmOnly,
    Destinations,
}

impl MogExitOptions {
    pub fn for_room(myroom: &MyRoomInfo, occupancy: MogHouseOccupancy) -> Self {
        let lists = if myroom.sub_map == ServerLoginMyroom::SUB_MAP_2F {
            occupancy == MogHouseOccupancy::Owner
        } else {
            !district_rows(myroom.exit_bit).is_empty()
        };
        if lists {
            Self::Destinations
        } else {
            Self::ConfirmOnly
        }
    }
}

/// The exit bit whose districts the list of `myroom` names: on the second floor that of the
/// home nation, else the bit of the login packet. The server gets the login's bit in
/// both cases (docs/charts/slash-commands-mog-house-words.md, "The exit list").
pub(super) fn listed_bit(myroom: &MyRoomInfo, home_nation: Option<u8>) -> u8 {
    match home_nation {
        Some(nation @ 0..=2) if myroom.sub_map == ServerLoginMyroom::SUB_MAP_2F => nation + 1,
        _ => myroom.exit_bit,
    }
}

/// Whose Mog House the player stands in.
///
/// The 0x067 self sync carries a guest byte: 1 in another character's house and
/// 0 in the player's own (docs/storage-command-observations.json). The door menu
/// differs by occupancy (docs/mog-house-visitor-signal-observations-20261215.json).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MogHouseOccupancy {
    #[default]
    Owner,
    Visitor,
    /// The own house record has not arrived in a city that waits for it. The
    /// door then takes the house as another character's.
    Unrecorded,
}

impl MogHouseOccupancy {
    /// An unknown guest byte gives the owner's door, as before this byte was read.
    pub fn from_guest(guest: Option<bool>) -> Self {
        if guest == Some(true) {
            Self::Visitor
        } else {
            Self::Owner
        }
    }

    /// The occupancy in `zone_id`, where a missing record can be awaited.
    pub fn in_zone(guest: Option<bool>, zone_id: u16) -> Self {
        if guest.is_none() && kuluu_snapshot::awaits_own_house_record(zone_id) {
            Self::Unrecorded
        } else {
            Self::from_guest(guest)
        }
    }
}

/// Row colours of a door list. "Change floors." is its third row.
pub(super) fn rows_with_dim_floors(dim: bool) -> Vec<Vec<ChoiceColorRun>> {
    let run = dim.then(|| ChoiceColorRun {
        start: 0,
        end: CHANGE_FLOORS_ROW.len() as u32,
        code: DIALOG_COLOR_UNAVAILABLE,
    });
    vec![Vec::new(), Vec::new(), run.into_iter().collect()]
}

/// The second destination list. The reference keeps the first list's prompt
/// and help bar, lists the districts and ends on a dim Mog Garden row; it has
/// no Cancel row, so Escape goes back (docs/mog-house-exit-destinations-
/// observations-20261215.json).
///
/// The rows name the districts of `listed`; a pick sends `exit_bit`.
pub(super) fn areas_menu(listed: u8, exit_bit: u8) -> Menu {
    let mut rows: Vec<(String, Action)> = district_rows(listed)
        .iter()
        .map(|&(label, slot)| {
            let exit = match exit_bit {
                0 => MogHouseExit::DistrictWithoutBit { slot },
                bit => MogHouseExit::from_bit_slot(bit, slot),
            };
            (label.to_string(), Action::Exit(exit))
        })
        .collect();
    rows.push((
        MOG_GARDEN_ROW.to_string(),
        Action::Refused(NOT_READY_FOR_MOG_GARDENS),
    ));
    let mut colors = vec![Vec::new(); rows.len() - 1];
    colors.push(vec![ChoiceColorRun {
        start: 0,
        end: MOG_GARDEN_ROW.len() as u32,
        code: DIALOG_COLOR_UNAVAILABLE,
    }]);
    Menu {
        view: MenuView {
            colors,
            ..MenuView::default()
        },
        level: None,
        npc_id: MH_DOOR_ENTITY_ID,
        npc_name: MH_DOOR_NAME,
        prompt: WHERE_TO_PROMPT.to_string(),
        rows,
    }
}
