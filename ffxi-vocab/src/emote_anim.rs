//! Emote id → emote-animation file + routine, the presentation half of an
//! emote (the server's MOTIONMES and the event opcodes carry only the id and
//! param; this table names the DAT routine that plays it).

/// The look-race byte the emote routine lengths were measured from (HumeM):
/// the reachable routines are race-uniform in length, so one install's HumeM
/// emote DATs stand in for every race's hold timer.
pub const EMOTE_LENS_RACE: u8 = 1;

pub const EMOTE_ROUTINES_PER_FILE: u16 = 8;

const SALUTE_NATION_MAX: u16 = 2;

fn em_routine(sub: u16) -> [u8; 4] {
    [
        b'e',
        b'm',
        b'0',
        b'0' + (sub % EMOTE_ROUTINES_PER_FILE) as u8,
    ]
}

/// The emote id of /hurray, whose routine follows the performer's main-hand weapon.
pub const HURRAY: u16 = 43;

/// The /hurray routine in emote file 9 for a main-hand weapon's motion index (its Info byte 0x03,
/// `Cib::motion_index`), or for no main-hand weapon. Reference observation:
/// `docs/emote-motion-routine-observations-20261215-implement-e684-w37.json`. Indexes the reference
/// was not seen with (7, 9, 11 and up) play the unarmed routine; em04 never played.
pub fn hurray_routine(main_weapon_motion: Option<u8>) -> [u8; 4] {
    match main_weapon_motion {
        Some(1 | 3 | 4 | 6) => *b"em00",
        Some(0) => *b"em01",
        Some(10) => *b"em02",
        Some(2) => *b"em03",
        Some(5 | 8) => *b"em05",
        _ => *b"em06",
    }
}

/// The emote id of /bell. Its s2c 0x05A param is the note, 0 (C3) to [`BELL_NOTE_MAX`].
pub const BELL: u16 = 73;
/// The highest bell note param. Emote files 13..=16 hold one routine per note: 25 routines, the
/// last one `em00` of file 16.
pub const BELL_NOTE_MAX: u16 = 24;
const BELL_FILE: u16 = 13;

/// The emote ids of /jobemote: [`JOB_FIRST`] plus the job id minus one.
pub const JOB_FIRST: u16 = 74;
pub const JOB_LAST: u16 = 95;
/// Emote files 17..=27 hold two jobs each, in job id order. `em00` and `em01` each start the
/// job's routine (`war0`, `mnk0`, ...), which sits with its clips and prop generators in a
/// directory of the same name.
const JOB_FILE: u16 = 17;
const JOBS_PER_FILE: u16 = 2;

/// The emote id of /aim. Its s2c 0x05A param is the ranged weapon's item id, or
/// [`AIM_WITHOUT_WEAPON`].
pub const AIM: u16 = 96;
/// The /aim param of a performer with no usable ranged weapon: none equipped, or a bow or gun
/// without ammunition. The reference prints a refusal and plays nothing
/// (`docs/aim-observer-reference-observer-w1-paired-observations-20261203.json`).
pub const AIM_WITHOUT_WEAPON: u16 = 65535;

/// Whether an emote reaches the alter egos its packet names. The reference keeps /bell and /aim
/// on the performer (`docs/charts/config-options-without-effect.md#alter-ego-emotes`).
pub fn spreads_to_alter_egos(emote_id: u16) -> bool {
    emote_id != BELL && emote_id != AIM
}
const AIM_FILE: u32 = 28;

/// The job id of a /jobemote emote id.
pub fn job_of_emote(emote_id: u16) -> Option<u16> {
    (JOB_FIRST..=JOB_LAST)
        .contains(&emote_id)
        .then(|| emote_id - JOB_FIRST + 1)
}

/// The /aim routine in emote file 28 for the ranged model's Info range byte. Each routine names
/// the clips of one ranged charge family: `em00` the bow's `yu`, `em01` the gun's and crossbow's
/// `gu`, `em02` the thrown weapon's `na` (the `lc06`, `lc03` and `lc04` clips of
/// `docs/ranged-attack-motion-observations.json`).
pub fn aim_routine(ranged_range_byte: Option<u8>) -> [u8; 4] {
    match ranged_range_byte {
        Some(3) => *b"em01",
        Some(4 | 5) => *b"em02",
        _ => *b"em00",
    }
}

/// What the performer holds, for the emotes whose routine follows it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PerformerWeapons {
    /// The main-hand weapon's motion index (Info byte 0x03), for /hurray.
    pub main_motion: Option<u8>,
    /// The ranged model's Info range byte, for /aim.
    pub ranged_range_byte: Option<u8>,
}

/// Emote id → (emote-file offset from the FFXiMain.dll race base, `em0N`
/// routine) for an actor with no weapon. See [`emote_routine_with_weapon`].
pub fn emote_routine(emote_id: u16, param: u16) -> Option<(u32, [u8; 4])> {
    emote_routine_with_weapon(emote_id, param, PerformerWeapons::default())
}

/// Emote id → (emote-file offset from the FFXiMain.dll race base, `em0N`
/// routine), given the performer's weapons for /hurray and /aim.
///
/// Most ids were derived from the retail HumeM emote DATs: each routine's motion
/// clip names its emote (bow/poi/sl1-3/kne/lau/wee, den/nod/wav/wel/gla/che/clp, …).
/// The gathering files 5..=7 follow the files' tool particles (ono0 axe, turu
/// pickaxe, kama sickle). Point and Bow are swapped in file 0, and Salute takes
/// em02..em04, one per nation (the 0x05A param). Ids 6..=33 and 36 sit at
/// (id+2)/8. Doubt, sulk, huh, shocked, slap and hurray are reference
/// observations (`docs/emote-motion-routine-observations-20261215-implement-e684-w37.json`):
/// doubt, sulk and shocked reuse file 2 routines, huh reuses /amazed, and /slap
/// plays no body motion. The bell, job and aim files are identified by the
/// clips and subroutines their routines name: `bel` clips with one `be??` note
/// generator per note, the job directories, and the ranged charge clips. Ids 39,
/// 45..=55 and 57..=64 come from the client's own id table and have no player
/// command (docs/map-auction-emote-rules-20261228.md). Returns
/// None when no body routine exists (face-only emotes, id gaps, a bell note
/// past the last one, a refused /aim).
pub fn emote_routine_with_weapon(
    emote_id: u16,
    param: u16,
    weapons: PerformerWeapons,
) -> Option<(u32, [u8; 4])> {
    match emote_id {
        0 => Some((0, *b"em01")),
        1 => Some((0, *b"em00")),
        2 => Some((0, em_routine(2 + param.min(SALUTE_NATION_MAX)))),
        3 => Some((0, *b"em05")),
        4 => Some((0, *b"em06")),
        5 => Some((0, *b"em07")),
        17 => None,
        34 => Some((2, *b"em03")),
        35 => Some((2, *b"em05")),
        37 => Some((3, *b"em00")),
        38 => Some((2, *b"em07")),
        6..=36 => {
            let shifted = emote_id + 2;
            Some((
                (shifted / EMOTE_ROUTINES_PER_FILE) as u32,
                em_routine(shifted % EMOTE_ROUTINES_PER_FILE),
            ))
        }
        39 => Some((4, *b"em07")),
        40 => Some((5, *b"em00")),
        41 => Some((6, *b"em00")),
        42 => Some((7, *b"em00")),
        HURRAY => Some((9, hurray_routine(weapons.main_motion))),
        44 => Some((11, *b"em00")),
        45..=47 => Some((10, em_routine(emote_id - 45))),
        48..=55 => Some((32, em_routine(emote_id - 48))),
        57..=63 => Some((34, em_routine(emote_id - 57))),
        64 => Some((36, *b"em01")),
        65..=68 => Some((12, em_routine(emote_id - 65))),
        BELL => (param <= BELL_NOTE_MAX).then(|| {
            (
                u32::from(BELL_FILE + param / EMOTE_ROUTINES_PER_FILE),
                em_routine(param),
            )
        }),
        JOB_FIRST..=JOB_LAST => {
            let job = emote_id - JOB_FIRST;
            Some((
                u32::from(JOB_FILE + job / JOBS_PER_FILE),
                em_routine(job % JOBS_PER_FILE),
            ))
        }
        AIM => (param != AIM_WITHOUT_WEAPON)
            .then(|| (AIM_FILE, aim_routine(weapons.ranged_range_byte))),
        _ => None,
    }
}

/// How an actor holds itself when an emote reaches it. A seated actor has its own, shorter list
/// of emote motions.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum EmotePosture {
    #[default]
    Standing,
    /// On the ground, from /sit.
    Ground,
    /// On a chair, from /sitchair.
    Chair,
}

const GROUND_FILE: u32 = 8;
const CHAIR_FILE: u32 = 29;
/// The emote ids that a seated actor has a motion for, in the routine order of its file.
const SEATED_EMOTES: [u16; 8] = [4, 5, 6, 7, 8, 9, 13, 37];

/// [`emote_routine_with_weapon`] for an actor in `posture`. An emote outside the seated list has
/// no motion while the actor sits (docs/charts/emote-blocking-states.md).
pub fn emote_routine_in_posture(
    emote_id: u16,
    param: u16,
    weapons: PerformerWeapons,
    posture: EmotePosture,
) -> Option<(u32, [u8; 4])> {
    let file = match posture {
        EmotePosture::Standing => return emote_routine_with_weapon(emote_id, param, weapons),
        EmotePosture::Ground => GROUND_FILE,
        EmotePosture::Chair => CHAIR_FILE,
    };
    let index = SEATED_EMOTES.iter().position(|&id| id == emote_id)?;
    Some((file, em_routine(index as u16)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_seated_actor_plays_only_the_eight_seated_emotes() {
        const CHEER: u16 = 12;
        const BOW: u16 = 1;
        let seated =
            |id, posture| emote_routine_in_posture(id, 0, PerformerWeapons::default(), posture);
        for (posture, file) in [(EmotePosture::Ground, 8), (EmotePosture::Chair, 29)] {
            assert_eq!(seated(4, posture), Some((file, *b"em00")));
            assert_eq!(seated(13, posture), Some((file, *b"em06")));
            assert_eq!(seated(37, posture), Some((file, *b"em07")));
            for id in [BOW, CHEER, BELL, JOB_FIRST, AIM] {
                assert_eq!(seated(id, posture), None, "emote {id}");
            }
        }
        assert_eq!(
            seated(CHEER, EmotePosture::Standing),
            emote_routine(CHEER, 0)
        );
    }

    #[test]
    fn event_only_ids_name_the_routines_of_the_client_table() {
        for (id, want) in [
            (39, (4, *b"em07")),
            (45, (10, *b"em00")),
            (47, (10, *b"em02")),
            (48, (32, *b"em00")),
            (55, (32, *b"em07")),
            (57, (34, *b"em00")),
            (63, (34, *b"em06")),
            (64, (36, *b"em01")),
        ] {
            assert_eq!(emote_routine(id, 0), Some(want), "emote {id}");
        }
        assert_eq!(emote_routine(56, 0), None);
    }
}
