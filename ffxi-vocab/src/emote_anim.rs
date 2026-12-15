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

/// Emote id → (emote-file offset from the FFXiMain.dll race base, `em0N`
/// routine) for an actor with no main-hand weapon. See [`emote_routine_with_weapon`].
pub fn emote_routine(emote_id: u16, param: u16) -> Option<(u32, [u8; 4])> {
    emote_routine_with_weapon(emote_id, param, None)
}

/// Emote id → (emote-file offset from the FFXiMain.dll race base, `em0N`
/// routine), given the performer's main-hand weapon motion index for /hurray.
///
/// Most ids were derived from the retail HumeM emote DATs: each routine's motion
/// clip names its emote (bow/poi/sl1-3/kne/lau/wee, den/nod/wav/wel/gla/che/clp, …).
/// The gathering files 5..=7 follow the files' tool particles (ono0 axe, turu
/// pickaxe, kama sickle). Point and Bow are swapped in file 0, and Salute takes
/// em02..em04, one per nation (the 0x05A param). Ids 6..=33 and 36 sit at
/// (id+2)/8. Doubt, sulk, huh, shocked, slap and hurray are reference
/// observations (`docs/emote-motion-routine-observations-20261215-implement-e684-w37.json`):
/// doubt, sulk and shocked reuse file 2 routines, huh reuses /amazed, and /slap
/// plays no body motion. Bell-ring and aim keep their em00 default; their
/// note- or weapon-keyed variants are unmapped. Returns None when no body
/// routine exists (face-only emotes, id gaps, unmapped job emotes).
pub fn emote_routine_with_weapon(
    emote_id: u16,
    param: u16,
    main_weapon_motion: Option<u8>,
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
        40 => Some((5, *b"em00")),
        41 => Some((6, *b"em00")),
        42 => Some((7, *b"em00")),
        HURRAY => Some((9, hurray_routine(main_weapon_motion))),
        44 => Some((11, *b"em00")),
        65..=68 => Some((12, em_routine(emote_id - 65))),
        73 => Some((10, *b"em00")),
        96 => Some((9, *b"em00")),
        _ => None,
    }
}
