//! Charge and release routines that take their motion from the actor's ranged Info byte.
//!
//! The ranged start routine `calg` and the ranged finish routine `shlg` author no Motion stage.
//! Each carries one equipment-motion stage (`EQUIPMENT_CHARGE_OPCODE` / `EQUIPMENT_RELEASE_OPCODE`)
//! that names another routine: `lc` (charge) or `ls` (release), then two decimal digits from the
//! ranged slot model's Info range byte. A bow (byte 6) aims with `lc06` and shoots with `ls06`, a
//! gun or crossbow (3) uses `lc03`/`ls03`, a chakram (4) `lc04`/`ls04`. Those routines own the
//! motions, and their upper-body clips also scale the ranged weapon branch in and out of view.
//! docs/ranged-attack-motion-observations.json records the original contract and the data.

use std::collections::HashMap;

use ffxi_dat::cib::{Cib, CIB_UNSET};
use ffxi_dat::datid::DatId;
use ffxi_dat::scheduler::{Scheduler, EQUIPMENT_CHARGE_OPCODE, EQUIPMENT_RELEASE_OPCODE};

/// The stage mode for songs: an instrument byte above 2 falls back to 0.
const SONG_MODE: u32 = 1;
/// The stage mode for geomancy: any byte other than the Geo handbell selects the Indi one.
const GEO_MODE: u32 = 2;
const HANDBELL_INDI: i32 = 0x0a;
const HANDBELL_GEO: i32 = 0x0b;

/// The range byte of a player look with an empty ranged slot, which draws ranged model 0: that
/// model's Info byte is 0. A reference Bard with no instrument sings with the `lc00` song pose
/// and a Geomancer with no handbell casts with `lc10`
/// (docs/solo-combat-paired-observations-20261128.json, r03-minuet and r04-indi).
pub(crate) const NO_RANGED_MODEL_BYTE: u8 = 0;

/// The range byte of a monster or NPC model, which has no ranged slot and so keeps the byte of
/// its own merged Info chunks. An unset byte stays unset and names no motion
/// (docs/monster-range-byte-static-read-implement-d433-w308-20261227.json).
pub(crate) fn own_range_byte(cib: Option<&Cib>) -> Option<u8> {
    Some(cib.map_or(CIB_UNSET, |cib| cib.range_type.to_u8()))
}

/// The range byte the equipment-motion stages read: the actor's Info byte, else
/// [`NO_RANGED_MODEL_BYTE`].
pub(crate) fn range_byte(ranged_info: Option<u8>) -> u8 {
    ranged_info.unwrap_or(NO_RANGED_MODEL_BYTE)
}

/// What a start or finish routine resolves to once its equipment-motion stage is applied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EquipmentRoutine {
    /// The routine has no equipment-motion stage; play it as authored.
    NotEquipment,
    /// The stage names nothing for this actor's Info byte, so no motion plays.
    Unresolved,
    /// The `lc??` or `ls??` routine that owns the motion.
    Named(DatId),
}

/// The routine an equipment-motion stage names. `range_byte` is the actor's Info range byte, read
/// as signed like the original: an unset byte (0xFF) is -1 and names nothing outside the geo mode.
pub(crate) fn equipment_motion_routine(opcode: u8, mode: u32, range_byte: u8) -> Option<DatId> {
    let prefix = match opcode {
        EQUIPMENT_CHARGE_OPCODE => "lc",
        EQUIPMENT_RELEASE_OPCODE => "ls",
        _ => return None,
    };
    let mut index = i32::from(range_byte as i8);
    match mode {
        SONG_MODE if index > 2 => index = 0,
        GEO_MODE if index != HANDBELL_GEO => index = HANDBELL_INDI,
        _ => {}
    }
    // The original builds two ASCII digits from the quotient and remainder by ten; the Info byte
    // never reaches 100, so two digits always suffice.
    (index >= 0).then(|| DatId::from_str(&format!("{prefix}{index:02}")))
}

/// Applies `routine`'s equipment-motion stage for an actor whose ranged Info byte is
/// `ranged_info`. `None` means a player look with no ranged model ([`NO_RANGED_MODEL_BYTE`]).
pub(crate) fn resolve_equipment_routine(
    routines: &HashMap<DatId, Scheduler>,
    routine: DatId,
    ranged_info: Option<u8>,
) -> EquipmentRoutine {
    let Some(stage) = routines.get(&routine).and_then(|s| {
        s.stages.iter().find(|t| {
            matches!(
                t.stage.raw_type,
                EQUIPMENT_CHARGE_OPCODE | EQUIPMENT_RELEASE_OPCODE
            )
        })
    }) else {
        return EquipmentRoutine::NotEquipment;
    };
    let mode = u32::from_le_bytes(stage.stage.id);
    match equipment_motion_routine(stage.stage.raw_type, mode, range_byte(ranged_info)) {
        Some(id) => EquipmentRoutine::Named(id),
        None => EquipmentRoutine::Unresolved,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(opcode: u8, mode: u32, byte: u8) -> Option<String> {
        equipment_motion_routine(opcode, mode, byte).map(|id| id.as_str())
    }

    #[test]
    fn ranged_mode_names_the_routine_from_the_range_byte() {
        let charge = EQUIPMENT_CHARGE_OPCODE;
        let release = EQUIPMENT_RELEASE_OPCODE;
        assert_eq!(named(charge, 0, 6).as_deref(), Some("lc06"), "bow");
        assert_eq!(named(release, 0, 6).as_deref(), Some("ls06"), "bow");
        assert_eq!(named(charge, 0, 3).as_deref(), Some("lc03"), "gun");
        assert_eq!(named(release, 0, 4).as_deref(), Some("ls04"), "chakram");
        assert_eq!(named(charge, 0, 5).as_deref(), Some("lc05"), "ammo");
        assert_eq!(named(charge, 0, 0xFF), None, "unset byte");
        assert_eq!(named(0x05, 0, 6), None, "not an equipment stage");
    }

    #[test]
    fn song_and_geo_modes_clamp_the_byte() {
        let charge = EQUIPMENT_CHARGE_OPCODE;
        assert_eq!(named(charge, SONG_MODE, 2).as_deref(), Some("lc02"));
        assert_eq!(named(charge, SONG_MODE, 6).as_deref(), Some("lc00"));
        assert_eq!(named(charge, SONG_MODE, 0xFF), None);
        assert_eq!(named(charge, GEO_MODE, 0x0b).as_deref(), Some("lc11"));
        assert_eq!(named(charge, GEO_MODE, 0xFF).as_deref(), Some("lc10"));
    }

    /// A `calg`-shaped routine: start marker, one equipment-motion stage carrying `mode`, end.
    fn routine_with(opcode: u8, mode: u32) -> HashMap<DatId, Scheduler> {
        let mut body = vec![0u8; ffxi_dat::scheduler::SCHEDULER_HEADER_LEN];
        body.extend_from_slice(&[0x01, 0x02, 0, 0, 0, 0, 0, 0]);
        body.extend_from_slice(&[opcode, 0x03, 0, 0, 0, 0, 0, 0]);
        body.extend_from_slice(&mode.to_le_bytes());
        body.extend_from_slice(&[0x00, 0x02, 0, 0, 0, 0, 0, 0]);
        let sched = Scheduler::parse(*b"calg", &body).expect("synthetic routine parses");
        HashMap::from([(DatId::from_str("calg"), sched)])
    }

    fn info_with_range_byte(byte: u8) -> Cib {
        const RANGE_BYTE_OFFSET: usize = 0x0E;
        let mut body = [CIB_UNSET; RANGE_BYTE_OFFSET + 1];
        body[RANGE_BYTE_OFFSET] = byte;
        Cib::parse(*b"info", &body).expect("synthetic Info parses")
    }

    // Model 1443 ships an unset byte, and models 1843-1846 ship byte 6.
    #[test]
    fn a_monster_names_its_motion_from_its_own_info_byte() {
        let unset = info_with_range_byte(CIB_UNSET);
        let bow = info_with_range_byte(6);
        for (opcode, bow_motion, bare_motion) in [
            (EQUIPMENT_CHARGE_OPCODE, "lc06", "lc00"),
            (EQUIPMENT_RELEASE_OPCODE, "ls06", "ls00"),
        ] {
            let routine = DatId::from_str("calg");
            let routines = routine_with(opcode, 0);
            let resolve = |byte| resolve_equipment_routine(&routines, routine, byte);
            assert_eq!(
                resolve(own_range_byte(Some(&unset))),
                EquipmentRoutine::Unresolved
            );
            assert_eq!(resolve(own_range_byte(None)), EquipmentRoutine::Unresolved);
            assert_eq!(
                resolve(own_range_byte(Some(&bow))),
                EquipmentRoutine::Named(DatId::from_str(bow_motion))
            );
            assert_eq!(
                resolve(None),
                EquipmentRoutine::Named(DatId::from_str(bare_motion)),
                "a player with an empty ranged slot"
            );
        }
    }

    #[test]
    fn resolving_reads_the_mode_from_the_stage() {
        let calg = DatId::from_str("calg");
        let routines = routine_with(EQUIPMENT_CHARGE_OPCODE, 0);
        assert_eq!(
            resolve_equipment_routine(&routines, calg, Some(6)),
            EquipmentRoutine::Named(DatId::from_str("lc06"))
        );
        assert_eq!(
            resolve_equipment_routine(&routines, calg, Some(ffxi_dat::cib::CIB_UNSET)),
            EquipmentRoutine::Unresolved,
            "unset Info byte"
        );
        assert_eq!(
            resolve_equipment_routine(&routines, calg, None),
            EquipmentRoutine::Named(DatId::from_str("lc00")),
            "no ranged model"
        );
        let song = routine_with(EQUIPMENT_CHARGE_OPCODE, SONG_MODE);
        assert_eq!(
            resolve_equipment_routine(&song, calg, None),
            EquipmentRoutine::Named(DatId::from_str("lc00")),
            "a song with no instrument takes the voice pose"
        );
        let geo = routine_with(EQUIPMENT_CHARGE_OPCODE, GEO_MODE);
        assert_eq!(
            resolve_equipment_routine(&geo, calg, None),
            EquipmentRoutine::Named(DatId::from_str("lc10"))
        );
        assert_eq!(
            resolve_equipment_routine(&routines, DatId::from_str("cast"), Some(6)),
            EquipmentRoutine::NotEquipment
        );
    }
}
