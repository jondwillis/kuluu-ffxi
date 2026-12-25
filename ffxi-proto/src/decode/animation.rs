//! Server entity animation bytes (the 0x0D/0x37 `server_status` field).

pub const NONE: u8 = 0;

pub const ATTACK: u8 = 1;

/// The server animation byte of a dying entity (`ANIMATION_DEATH`). A synthetic `setHP(0)` sends it
/// before the entity's `hp_pct` reads 0.
pub const DEATH: u8 = 3;

/// The byte before [`DEATH`], which the reference reads the same way. Its server name is unknown.
pub const DEFEATED: u8 = 2;

/// Whether a server status byte marks a character as defeated
/// (docs/own-nameplate-colour-observations-20261220.json). A revived character keeps this byte
/// while its HP is already above 0.
pub fn is_defeated(status: u8) -> bool {
    matches!(status, DEFEATED | DEATH)
}

/// The server animation byte while a player is in an event (`ANIMATION_EVENT`).
pub const EVENT: u8 = 4;

pub const HEALING: u8 = 33;

/// A crafter at work (`ANIMATIONTYPE` synth). The server sets it with s2c 0x030 and
/// clears it when the result is ready.
pub const SYNTH: u8 = 44;

pub const SIT: u8 = 47;

/// The first and last byte of the chair run (`/sitchair`): chair 0 to chair 20.
pub const SITCHAIR_FIRST: u8 = 63;
pub const SITCHAIR_LAST: u8 = 83;

/// The chair number of a seated animation byte, or `None` off the chair run.
pub fn chair_index(animation: u8) -> Option<u8> {
    (SITCHAIR_FIRST..=SITCHAIR_LAST)
        .contains(&animation)
        .then(|| animation - SITCHAIR_FIRST)
}

/// A ranged attack in flight (`enum ANIMATIONTYPE`, vendor/server/data/enums/animation.yaml `ranged`).
pub const RANGED: u8 = 48;

/// A door's swing state. Retail keeps the same value as the door actor's
/// `GameStatus` (research/XIClient/src/XIClient/include/World/Actor/GameStatus.h, `D_OPEN` /
/// `D_CLOSE`), so this one byte is the whole of what the server says about a
/// door — the swing itself is the client's, driven from the zone DAT's per-door
/// `open`/`clos` routines (`enum ANIMATIONTYPE`,
/// vendor/server/data/enums/animation.yaml).
pub const OPEN_DOOR: u8 = 8;
pub const CLOSE_DOOR: u8 = 9;

/// The statuses an event writes to a door: 0x4C/0x4D's pair and 0x8E/0x8F's 45 and 46
/// (docs/reference-citation-events-vm-contracts.json).
pub const EVENT_DOOR_STATUSES: [u8; 4] = [OPEN_DOOR, CLOSE_DOOR, 45, 46];

/// A lift platform's leg (`enum ANIMATIONTYPE`, vendor/server/data/enums/animation.yaml
/// `elevator_up` / `elevator_down`). The server sets the byte when a leg starts and
/// never moves the platform or its riders
/// (vendor/server/src/map/transports/elevator_handler.cpp `start`); the client runs the
/// zone DAT's `mv01` / `mv10` routine between the RID chunk's two floor heights.
pub const ELEVATOR_UP: u8 = 10;
pub const ELEVATOR_DOWN: u8 = 11;

/// Riding a chocobo — the classic mount, which retail renders from a dedicated
/// PC race config rather than the generic mount model block. Noble Chocobo also
/// arrives as `CHOCOBO`; the two differ only in `CustomProperties[1]`
/// (vendor/server/src/map/entities/char_entity.cpp,
/// CCharEntity::tryStartNextEvent).
pub const CHOCOBO: u8 = 5;

/// Riding any non-chocobo mount; the specific one comes from the packet's mount
/// index, not from this byte.
pub const MOUNT: u8 = 85;

/// `CBattleEntity::isMounted` (vendor/server/src/map/entities/battle_entity.cpp)
/// — the single predicate the server itself uses to gate mount speed and to refuse
/// actions, so the client must agree with it exactly.
pub fn is_mounted(animation: u8) -> bool {
    animation == CHOCOBO || animation == MOUNT
}

// ANIMATIONTYPE, vendor/server/data/enums/animation.yaml. The server writes
// these into the entity's server_status (the 0x0D/0x37 animation byte) and broadcasts
// them; the client maps each to the matching fsh* model clip (research/xim Actor.kt updateFishingState).
// The pre-overhaul (38-43,50) and current (56-62) fishing systems share fsh0..fsh6.
pub const FISHING_FISH_OLD: u8 = 38;
pub const FISHING_CAUGHT_OLD: u8 = 39;
pub const FISHING_ROD_BREAK_OLD: u8 = 40;
pub const FISHING_LINE_BREAK_OLD: u8 = 41;
pub const FISHING_MONSTER_OLD: u8 = 42;
pub const FISHING_STOP_OLD: u8 = 43;
pub const FISHING_START_OLD: u8 = 50;

pub const FISHING_START: u8 = 56;
pub const FISHING_FISH: u8 = 57;
pub const FISHING_CAUGHT: u8 = 58;
pub const FISHING_ROD_BREAK: u8 = 59;
pub const FISHING_LINE_BREAK: u8 = 60;
pub const FISHING_MONSTER: u8 = 61;
pub const FISHING_STOP: u8 = 62;

/// Phase index 0..=6 of a fishing macro-state animation byte (current or pre-overhaul),
/// or `None` if the byte is not a fishing animation. The index selects the `fsh<n>` clip:
/// 0=cast/wait, 1=fighting, 2=caught fish, 3=rod break, 4=line break, 5=caught monster,
/// 6=stop/cancel.
pub fn fishing_phase(animation: u8) -> Option<u8> {
    Some(match animation {
        FISHING_START | FISHING_START_OLD => 0,
        FISHING_FISH | FISHING_FISH_OLD => 1,
        FISHING_CAUGHT | FISHING_CAUGHT_OLD => 2,
        FISHING_ROD_BREAK | FISHING_ROD_BREAK_OLD => 3,
        FISHING_LINE_BREAK | FISHING_LINE_BREAK_OLD => 4,
        FISHING_MONSTER | FISHING_MONSTER_OLD => 5,
        FISHING_STOP | FISHING_STOP_OLD => 6,
        _ => return None,
    })
}
