//! The frame for an event's zone window (0xCC cases 0x10 and 0x11). The
//! offered zones come from the user's own `FFXiMain.dll`, read when the window
//! opens.

use ffxi_dat::main_dll::{MainDll, PassageZone};
use ffxi_dat::DatRoot;
use ffxi_event::AreaPicker;
use kuluu_snapshot::{AreaPickList, AreaPickZone};

use super::ActiveEvent;
use crate::state::DialogState;

/// The opcode a missing zone table names in the event's error line.
pub(super) const OPCODE: u8 = 0xCC;

/// The window's frame: no choice rows, and the viewer answers with the picked
/// zone id as the event choice. `None` when the install gives no zone table,
/// which ends the event.
pub(super) fn frame(
    active: &ActiveEvent,
    cancel_armed: bool,
    picker: AreaPicker,
    dat_root: Option<&DatRoot>,
) -> Option<DialogState> {
    let list = offered(zone_table(dat_root), picker)?;
    Some(DialogState {
        event_id: active.agent_event_id,
        npc_id: active.unique_no,
        npc_name: active.npc_name.clone(),
        act_index: active.act_index,
        event_para: active.event_id,
        area_picker: Some(list),
        cancel_armed,
        ..DialogState::default()
    })
}

fn zone_table(dat_root: Option<&DatRoot>) -> Vec<PassageZone> {
    dat_root
        .and_then(|root| MainDll::load(root.root()).ok())
        .map(|dll| dll.passage_zones())
        .unwrap_or_default()
}

/// The zones of `table` that `picker` offers, or `None` when the table is
/// missing. A filter that leaves no zone still opens the window.
fn offered(table: Vec<PassageZone>, picker: AreaPicker) -> Option<AreaPickList> {
    if table.is_empty() {
        return None;
    }
    let zones = table
        .iter()
        .filter(|zone| zone.offered(picker.size, picker.belligerency))
        .map(|zone| AreaPickZone {
            zone: zone.zone,
            level: if picker.belligerency {
                zone.belligerency_cap
            } else {
                zone.level
            },
        })
        .collect();
    Some(AreaPickList {
        zones,
        belligerency: picker.belligerency,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zone(zone: u16, size: u8, cap: u8) -> PassageZone {
        PassageZone {
            zone,
            size,
            level: 5,
            belligerency_cap: cap,
        }
    }

    fn ids(list: Option<AreaPickList>) -> Vec<u16> {
        list.expect("a table")
            .zones
            .iter()
            .map(|row| row.zone)
            .collect()
    }

    #[test]
    fn the_window_offers_the_zones_its_mode_keeps() {
        let table = vec![zone(5, 2, 90), zone(100, 2, 0), zone(103, 1, 0)];
        let ordinary = AreaPicker {
            size: 2,
            belligerency: false,
        };
        assert_eq!(ids(offered(table.clone(), ordinary)), [5, 100]);
        let belligerency = AreaPicker {
            size: 2,
            belligerency: true,
        };
        let capped = offered(table, belligerency).expect("a table");
        assert_eq!(capped.level(5), Some(90));
        assert_eq!(capped.zones.len(), 1);
    }

    #[test]
    fn a_missing_install_or_table_gives_no_window() {
        let picker = AreaPicker {
            size: 1,
            belligerency: false,
        };
        assert!(zone_table(None).is_empty());
        assert_eq!(offered(Vec::new(), picker), None);
    }
}
